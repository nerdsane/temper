//! The hooks door (S-DOOR-05): a delivery to `POST /tenants/<tenant>/apps/<app>/hooks/<path>` runs the first move of the
//! route the app's deployed bundle declares at that path whose conditions hold, once per event, as that route.
//!
//! The door finds the tenant's log from the cluster's, the app from the tenant's log and the deployed bundle from the
//! app's control actor, as any move does. It reads the route from that bundle, and its verifier checks the delivery
//! before any move is asked: the key's version from the tenant's log, then the node, which alone holds the vault,
//! answers only whether the delivery carries what that key signs ([`HookCheck`]). A delivery that is not signed, or is
//! signed outside the freshness window, moves nothing. The move's principal is the route itself
//! ([`CallerKind::Hook`]), with the route's name as its id and no one it acts for, and its idempotency key is the
//! route's name and the event's id, so a redelivery of one event replays the first move's receipt (S-COMMIT-03); a
//! route that declares no event id takes its body's digest, so two deliveries of one body are one event. A delivery
//! that no move's conditions take is answered 200 `ignored`, naming its route, so a provider sends it no more. Every
//! delivery that does not verify, whatever failed, is the one answer 401 `not_verified`, after the same two asks, the
//! key's version and the node's check.

use temper_ir::hash::sha256;
use temper_ir::json::Json;
use temper_ir::kinds::App;
use temper_ir::kinds::door::{Door, HookMove, KeyPlace, Part, Route, VerifierKind};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{HOOK_FRESHNESS, Milliseconds};
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::caller::platform_read;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, vault_entry_ask, vault_entry_version};

use crate::json::{as_value, parse, quoted};
use crate::refusal::{Status, answer, refused, unavailable};
use crate::route::actor_of;
use crate::{Api, ApiRequest, At, Conditions, HookCheck, MoveOf, Moving, Turn, asking, done, status};

/// What every key a hook's move is kept under starts with: a caller's request may name none (`key_of`).
pub(crate) const HOOK_KEYS: &str = "hook/";

/// One delivery to a route's path, as it came, on its way to the move it makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hooking {
    tenant: TenantId,
    app: AppId,
    path: String,
    /// The request's own path, which an answer that no route is declared there names, as the shell's does.
    asked: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    now_ms: u64,
}

/// Where a delivery is on its way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HookAt {
    /// The cluster's log is asked which log is the tenant's.
    Tenant(Box<Hooking>),
    /// The tenant's log is asked the app's actors.
    App { hooking: Box<Hooking>, log: String },
    /// The app's control actor is asked its deployed bundle.
    Pointer {
        hooking: Box<Hooking>,
        log: String,
        actors: String,
    },
    /// The tenant's log is asked the version of the route's key.
    KeyVersion(Box<Checking>),
    /// The node is asked whether the delivery carries what that key signs.
    Verify(Box<Checking>),
}

/// A delivery its route was found for, with what its verifier checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Checking {
    hooking: Box<Hooking>,
    actors: String,
    bundle: String,
    route: Route,
    check: HookCheck,
    version: u64,
    /// That the delivery already fails its verifier (no signature, no signed time, or one past the window), which is
    /// answered only once the key has been read and checked as for any other, so every refusal is one answer at one
    /// cost and a caller learns nothing of which part failed.
    doomed: bool,
}

/// The route's path under the app, as a delivery names it, matched segment by segment.
fn same_path(declared: &str, asked: &str) -> bool {
    let declared = declared.split('/').filter(|segment| !segment.is_empty());
    declared.eq(asked.split('/').filter(|segment| !segment.is_empty()))
}

/// The value of the one header by this name, which a delivery must carry once.
fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut found = headers.iter().filter(|(key, _)| key.eq_ignore_ascii_case(name));
    let (_, value) = found.next()?;
    found.next().is_none().then_some(value.as_str())
}

/// What a pointer (RFC 6901) finds in a delivery's body.
enum Pointed {
    At(Json),
    /// The body is JSON and an object on the way has no member by the pointer's next name, or a list no item at its
    /// index.
    LeftOut,
    /// The body is no JSON, the pointer is not one, a name on the way is held twice, or the way runs through a value
    /// that holds none.
    Unreadable,
}

fn pointed(body: &[u8], pointer: &str) -> Pointed {
    let Some(mut at) = parse(body) else {
        return Pointed::Unreadable;
    };
    if pointer.is_empty() {
        return Pointed::At(at);
    }
    let Some(tokens) = pointer.strip_prefix('/') else {
        return Pointed::Unreadable;
    };
    for token in tokens.split('/') {
        let token = token.replace("~1", "/").replace("~0", "~");
        at = match at {
            Json::Object(fields) => {
                let mut named = fields.into_iter().filter(|(key, _)| *key == token);
                let Some((_, value)) = named.next() else {
                    return Pointed::LeftOut;
                };
                if named.next().is_some() {
                    return Pointed::Unreadable;
                }
                value
            }
            Json::Array(items) => match token.parse::<usize>() {
                Ok(index) => match items.into_iter().nth(index) {
                    Some(item) => item,
                    None => return Pointed::LeftOut,
                },
                Err(_) => return Pointed::Unreadable,
            },
            Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) => return Pointed::Unreadable,
        };
    }
    Pointed::At(at)
}

/// The JSON value at this pointer in this body.
fn at_pointer(body: &[u8], pointer: &str) -> Option<Json> {
    match pointed(body, pointer) {
        Pointed::At(json) => Some(json),
        Pointed::LeftOut | Pointed::Unreadable => None,
    }
}

/// Whether a delivery leaves this part out: it carries no header by its name, or its body is JSON with nothing at its
/// pointer.
fn left_out(hooking: &Hooking, part: &Part) -> bool {
    match part {
        Part::Header(name) => !hooking
            .headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name.as_str())),
        Part::Body(pointer) => matches!(pointed(&hooking.body, pointer.as_str()), Pointed::LeftOut),
    }
}

/// A part of a delivery as text: a header's value, or a body's text or number at a pointer.
fn text_of(hooking: &Hooking, part: &Part) -> Option<String> {
    match part {
        Part::Header(name) => header(&hooking.headers, name.as_str()).map(str::to_owned),
        Part::Body(pointer) => match at_pointer(&hooking.body, pointer.as_str())? {
            Json::Text(text) => Some(text),
            Json::Number(number) => Some(number.to_decimal()),
            Json::Null | Json::Bool(_) | Json::Array(_) | Json::Object(_) => None,
        },
    }
}

/// A part of a delivery as a move's input value: a header's value as text, a body's value as the move door reads one.
fn value_of(hooking: &Hooking, part: &Part) -> Option<Value> {
    match part {
        Part::Header(name) => header(&hooking.headers, name.as_str()).map(|text| Value::Text(text.into())),
        Part::Body(pointer) => as_value(at_pointer(&hooking.body, pointer.as_str())?),
    }
}

/// The one answer to a delivery that does not verify, whatever failed: its signature or token, its signed time, or
/// the key it is checked against.
fn not_verified() -> Turn {
    done(refused(Status::NotVerified, "not_verified"))
}

impl Api {
    /// A delivery to a route's path: the cluster's log is asked first which log is its tenant's.
    pub(crate) fn begin_hook(tenant: TenantId, app: AppId, path: String, request: &ApiRequest, now_ms: u64) -> Turn {
        let hooking = Box::new(Hooking {
            tenant,
            app,
            path,
            asked: request.path.split('?').next().unwrap_or_default().to_owned(),
            headers: request.headers.clone(),
            body: request.body.clone(),
            now_ms,
        });
        match platform_read(PlatformAction::ReadTenants, Vec::new()) {
            Some(body) => asking(
                CLUSTER_LOG.to_owned(),
                body,
                At::Hook(Box::new(HookAt::Tenant(hooking))),
            ),
            None => done(unavailable()),
        }
    }

    pub(crate) fn heard_hook(&self, at: HookAt, reply: Option<&[u8]>) -> Turn {
        match at {
            HookAt::Tenant(hooking) => {
                let Some(PlatformReply::Found { fact, .. }) = crate::platform_reply(reply) else {
                    return done(unavailable());
                };
                let Some(log) = status::log_of_tenant(&fact, hooking.tenant) else {
                    return done(refused(Status::NotFound, "no_such_tenant"));
                };
                let app = hooking.app;
                Self::ask_log_of_app(log.clone(), app, At::Hook(Box::new(HookAt::App { hooking, log })))
            }
            HookAt::App { hooking, log } => Self::ask_pointer_of_app(crate::platform_reply(reply), |actors| {
                At::Hook(Box::new(HookAt::Pointer { hooking, log, actors }))
            }),
            HookAt::Pointer { hooking, log, actors } => {
                self.heard_hook_pointer(crate::control_reply(reply), hooking, log, actors)
            }
            HookAt::KeyVersion(checking) => match reply.and_then(vault_entry_version) {
                // A key the log holds no value for is checked at version 0, which holds none, so it costs what any
                // other check does and fails as one.
                Some(version) => {
                    let doomed = checking.doomed || version.is_none();
                    let version = version.unwrap_or(0);
                    let checking = Box::new(Checking {
                        version,
                        doomed,
                        ..*checking
                    });
                    asking(String::new(), Vec::new(), At::Hook(Box::new(HookAt::Verify(checking))))
                }
                None => done(unavailable()),
            },
            // Only the node answers this one ([`Api::hook_checked`]); a shell that asks it of an actor has no vault.
            HookAt::Verify(checking) => self.heard_hook_checked(None, *checking),
        }
    }

    fn heard_hook_pointer(
        &self,
        reply: Option<ControlReply>,
        hooking: Box<Hooking>,
        log: String,
        actors: String,
    ) -> Turn {
        let bundle = match crate::deployed_pointer(reply) {
            Ok((bundle, _)) => bundle,
            Err(turn) => return turn,
        };
        let Some(held) = self.held_of(&actors, &bundle) else {
            return done(unavailable());
        };
        let Some(route) = route_at(held.app(), &hooking.path) else {
            return crate::undeclared_route("POST", &hooking.asked);
        };
        let key_header = header_of_key(held.app(), &route.verifier.key).unwrap_or_default();
        let carried = header(&hooking.headers, &key_header).unwrap_or_default();
        let mut doomed = carried.is_empty();
        let signed_time = match &route.verifier.kind {
            VerifierKind::RequestSignature {
                signed_time: Some(part),
                ..
            } => {
                let time = text_of(&hooking, part).unwrap_or_default();
                let fresh = time.trim().parse::<u64>().ok().is_some_and(|seconds| {
                    let at_ms = seconds.saturating_mul(1000);
                    HOOK_FRESHNESS
                        .within(Milliseconds(hooking.now_ms.abs_diff(at_ms)))
                        .is_ok()
                });
                doomed = doomed || !fresh;
                Some(time.into_bytes())
            }
            VerifierKind::RequestSignature { signed_time: None, .. } | VerifierKind::Token => None,
        };
        let check = HookCheck {
            kind: route.verifier.kind.clone(),
            handle: route.verifier.key.clone(),
            body: hooking.body.clone(),
            carried: carried.as_bytes().to_vec(),
            signed_time,
        };
        let Ok(ask) = vault_entry_ask(hooking.app, &route.verifier.key) else {
            return done(unavailable());
        };
        let checking = Box::new(Checking {
            hooking,
            actors,
            bundle,
            route,
            check,
            version: 0,
            doomed,
        });
        asking(log, ask, At::Hook(Box::new(HookAt::KeyVersion(checking))))
    }

    /// What the node said of a delivery's signature: `None` is that it could not read the key now.
    pub(crate) fn heard_hook_checked(&self, said: Option<bool>, checking: Checking) -> Turn {
        match said {
            Some(true) if !checking.doomed => {}
            Some(_) => return not_verified(),
            None => return done(unavailable()),
        }
        let hooking = &checking.hooking;
        let Some(one) = checking.route.moves.iter().find(|one| holds(hooking, one)) else {
            return done(answer(
                Status::Done,
                &[
                    ("outcome", quoted("ignored")),
                    ("route", quoted(checking.route.name.as_str())),
                ],
            ));
        };
        let event = match &checking.route.event_id {
            Some(part) => match text_of(hooking, part) {
                Some(event) => event,
                None => return done(refused(Status::Malformed, "no_event_id")),
            },
            // A route that declares no event id dedupes by its body's digest, so two deliveries of one body are one event,
            // whatever else differs, their signed times included: a provider whose distinct events can share a body must
            // name its event id, or the second is answered as a redelivery of the first.
            None => sha256(&hooking.body).hex(),
        };
        // The event's digest, not the event, so the key holds whatever a provider names an event by and stays one length.
        let key = format!(
            "{HOOK_KEYS}{}/{}",
            checking.route.name.as_str(),
            sha256(event.as_bytes()).hex()
        );
        let Some(record) = text_of(hooking, &one.id).and_then(|id| OpaqueId::parse(&id).ok()) else {
            return done(refused(Status::Malformed, "no_record_id"));
        };
        let mut request = Vec::new();
        for (field, part) in &one.inputs {
            // A part the delivery leaves out is left out of the move, for the move's input schema to judge as it
            // judges a person's request that leaves a key out: an optional input is `None`, a required one is refused
            // (S-IR-06). A part that is there but is no value is malformed.
            if left_out(hooking, part) {
                continue;
            }
            let Some(value) = value_of(hooking, part) else {
                return done(refused(Status::Malformed, "malformed_body"));
            };
            request.push((field.as_str().to_owned(), value));
        }
        let (Ok(id), Some(actor)) = (
            OpaqueId::parse(checking.route.name.as_str()),
            actor_of(&one.record, record.as_str()),
        ) else {
            return done(unavailable());
        };
        let moving = Box::new(Moving {
            principal: Principal::verified(CallerKind::Hook, id, None),
            read: Vec::new(),
            actor,
            request,
            set: one.record.clone(),
            record: record.to_string(),
            action: MoveOf::Action(one.action.clone()),
            key,
            conditions: Conditions::default(),
            made: false,
        });
        self.move_under(&checking.actors, checking.bundle.clone(), moving, hooking.now_ms)
    }
}

/// The route this app's bundle declares at this path, if it declares one.
fn route_at(app: &App, path: &str) -> Option<Route> {
    app.doors.iter().find_map(|door| match door {
        Door::Route(route) if same_path(route.path.as_str(), path) => Some(route.clone()),
        Door::Route(_) | Door::KeyHandle(_) | Door::Destination(_) | Door::Mark(_) => None,
    })
}

/// The header a route's key handle is read from, which admission holds is a header (`RouteKeyNotInAHeader`).
fn header_of_key(app: &App, handle: &Name) -> Option<String> {
    let Door::KeyHandle(key) = app.door(handle)? else {
        return None;
    };
    let KeyPlace::Header(name) = &key.place else {
        return None;
    };
    Some(name.as_str().to_owned())
}

/// Whether every condition of this move holds of this delivery.
fn holds(hooking: &Hooking, one: &HookMove) -> bool {
    one.when
        .iter()
        .all(|condition| text_of(hooking, &condition.part).as_deref() == Some(condition.is.as_str()))
}

impl Checking {
    /// What the node checks, under the app the control actor of these actors' names is of, at the key's version.
    pub(crate) fn asked(&self) -> (String, u64, &HookCheck) {
        (format!("{}{CONTROL_ACTOR}", self.actors), self.version, &self.check)
    }
}
