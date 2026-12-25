//! The hook verifier (S-DOOR-05): a delivery to `POST /tenants/<tenant>/apps/<app>/hooks/<path>` runs the first move of the
//! route the app's deployed bundle declares at that path whose conditions hold, once per event, as that route.
//!
//! The integration finds the tenant's log from the cluster's, the app from the tenant's log and the deployed bundle from the
//! app's control actor, as any move does. It reads the route from that bundle, asks the tenant's log for the sealed
//! version of each key handle the route declares, and asks the node — which alone holds the vault and the compiled
//! verifying module — whether the delivery verifies ([`HookCheck`]). A delivery that does not verify, or whose signed
//! timestamp is outside `HOOK_FRESHNESS`, moves nothing. The move's principal is the route itself
//! ([`CallerKind::Hook`]), with the route's name as its id and no one it acts for, and its idempotency key is the
//! route's name and the event's id, so a redelivery of one event replays the first move's receipt (S-COMMIT-03); a
//! route that declares no event id takes its body's digest, so two deliveries of one body are one event. A delivery
//! that no move's conditions take is answered 200 `ignored`, naming its route, so a provider sends it no more. Every
//! delivery that does not verify, whatever failed, is the one answer 401 `not_verified`.

use temper_ir::hash::sha256;
use temper_ir::json::Json;
use temper_ir::kinds::App;
use temper_ir::kinds::integration::{HookMove, Integration, Part, Route};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::scope::{AppId, TenantId};
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::caller::platform_read;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformReply, vault_entry_ask, vault_entry_version};

use crate::json::{as_value, parse, quoted};
use crate::refusal::{Status, answer, refused, unavailable};
use crate::route::actor_of;
use crate::{Api, ApiRequest, At, Conditions, HookCheck, MoveOf, Moving, Turn, asking, done, status, trace_of};

/// What every key a hook's move is kept under starts with: a caller's request may name none (`key_of`).
pub(crate) const HOOK_KEYS: &str = "hook/";

/// One delivery to a route's path, as it came, on its way to the move it makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hooking {
    tenant: TenantId,
    app: AppId,
    method: String,
    path: String,
    /// The request's full path and query as received, handed to the verifying module in `request.path`.
    request_path: String,
    /// The request's own path without query, which an answer that no route is declared there names, as the shell's does.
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
    /// The tenant's log is asked the version of each key handle in `route.verifier.keys` in order.
    KeyVersion(Box<Checking>),
    /// The node is asked whether the delivery verifies under the route's sealed verifying module and vault keys.
    Verify(Box<Checking>),
}

/// A delivery its route was found for, with what its verifier checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Checking {
    hooking: Box<Hooking>,
    log: String,
    actors: String,
    /// The app's deployed bundle and the position of its control log the pointer was read at, which its move is built
    /// under.
    pointer: (String, u64),
    route: Route,
    check: HookCheck,
    /// Index of the key handle in `route.verifier.keys` currently being asked of the tenant's log.
    next_key: usize,
}

/// The route's path under the app, as a delivery names it, matched segment by segment.
fn same_path(declared: &str, asked: &str) -> bool {
    let declared = declared.split('/').filter(|segment| !segment.is_empty());
    declared.eq(asked.split('/').filter(|segment| !segment.is_empty()))
}

/// The value of the one header by this name, which a delivery must carry once: `Some(None)` when it carries none,
/// `None` when it carries more than one.
fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<Option<&'a str>> {
    let mut found = headers.iter().filter(|(key, _)| key.eq_ignore_ascii_case(name));
    let first = found.next().map(|(_, value)| value.as_str());
    found.next().is_none().then_some(first)
}

/// The JSON value at this pointer (RFC 6901) in this body: `Some(None)` when the body is JSON and an object on the way
/// has no member by the pointer's next name, or a list no item at its index, so the delivery leaves the part out;
/// `None` when the body is no JSON, the pointer is not one, a name on the way is held twice, or the way runs through a
/// value that holds none.
fn at_pointer(body: &[u8], pointer: &str) -> Option<Option<Json>> {
    let mut at = parse(body)?;
    if pointer.is_empty() {
        return Some(Some(at));
    }
    for token in pointer.strip_prefix('/')?.split('/') {
        let token = token.replace("~1", "/").replace("~0", "~");
        let next = match at {
            Json::Object(fields) => {
                let mut named = fields.into_iter().filter(|(key, _)| *key == token);
                let next = named.next().map(|(_, value)| value);
                if named.next().is_some() {
                    return None;
                }
                next
            }
            Json::Array(items) => items.into_iter().nth(token.parse::<usize>().ok()?),
            Json::Null | Json::Bool(_) | Json::Number(_) | Json::Text(_) => return None,
        };
        let Some(next) = next else { return Some(None) };
        at = next;
    }
    Some(Some(at))
}

/// A part of a delivery as text: a header's value, or a body's text or number at a pointer.
fn text_of(hooking: &Hooking, part: &Part) -> Option<String> {
    match part {
        Part::Header(name) => header(&hooking.headers, name.as_str())?.map(str::to_owned),
        Part::Body(pointer) => match at_pointer(&hooking.body, pointer.as_str())?? {
            Json::Text(text) => Some(text),
            Json::Number(number) => Some(number.to_decimal()),
            Json::Null | Json::Bool(_) | Json::Array(_) | Json::Object(_) => None,
        },
    }
}

/// A part of a delivery as a move's input value: a header's value as text, a body's value as the move integration reads one.
/// `Some(None)` when the delivery leaves the part out, so the move's input schema judges it as it judges a person's
/// request that leaves a key out: an optional input is `None`, a required one is refused (S-IR-06). A part that is
/// there but is no value is `None`, malformed.
fn value_of(hooking: &Hooking, part: &Part) -> Option<Option<Value>> {
    match part {
        Part::Header(name) => header(&hooking.headers, name.as_str()).map(|text| Some(Value::Text(text?.into()))),
        Part::Body(pointer) => match at_pointer(&hooking.body, pointer.as_str())? {
            Some(json) => as_value(json).map(Some),
            None => Some(None),
        },
    }
}

/// The one answer to a delivery that does not verify, whatever failed: its signature or token, its signed time, the
/// verifying module trapping or running out of fuel, or the keys it is checked against.
fn not_verified() -> Turn {
    done(refused(Status::NotVerified, "not_verified"))
}

impl Api {
    /// A delivery to a route's path: the cluster's log is asked first which log is its tenant's.
    pub(crate) fn begin_hook(tenant: TenantId, app: AppId, path: String, request: &ApiRequest, now_ms: u64) -> Turn {
        let hooking = Box::new(Hooking {
            tenant,
            app,
            method: request.method.clone(),
            path,
            request_path: request.path.clone(),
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
            HookAt::KeyVersion(mut checking) => match reply.and_then(vault_entry_version) {
                Some(version) => {
                    let Some(handle) = checking.route.verifier.keys.get(checking.next_key).cloned() else {
                        return done(unavailable());
                    };
                    checking.check.keys.push((handle, version));
                    checking.next_key = checking.next_key.saturating_add(1);
                    if let Some(next_handle) = checking.route.verifier.keys.get(checking.next_key) {
                        let Ok(ask) = vault_entry_ask(checking.hooking.app, next_handle) else {
                            return done(unavailable());
                        };
                        let log = checking.log.clone();
                        asking(log, ask, At::Hook(Box::new(HookAt::KeyVersion(checking))))
                    } else {
                        asking(String::new(), Vec::new(), At::Hook(Box::new(HookAt::Verify(checking))))
                    }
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
        let (bundle, under) = match crate::deployed_pointer(reply) {
            Ok(pointer) => pointer,
            Err(turn) => return turn,
        };
        let Some(held) = self.held_of(&actors, &bundle) else {
            return done(unavailable());
        };
        let Some(route) = route_at(held.app(), &hooking.path) else {
            return crate::undeclared_route("POST", &hooking.asked);
        };
        // A legacy IR 20 route has no verifying middleware and fails closed until re-admitted (Option A, decision 224).
        let Some(middleware) = route.verifier.middleware.clone() else {
            return not_verified();
        };
        let check = HookCheck {
            bundle: bundle.clone(),
            middleware,
            params: route.verifier.params.clone(),
            keys: Vec::new(),
            method: hooking.method.clone(),
            path: hooking.request_path.clone(),
            headers: hooking.headers.clone(),
            body: hooking.body.clone(),
            now_ms: hooking.now_ms,
        };
        let first_key = route.verifier.keys.first().cloned();
        let checking = Box::new(Checking {
            hooking,
            log: log.clone(),
            actors,
            pointer: (bundle, under),
            route,
            check,
            next_key: 0,
        });
        match first_key {
            Some(handle) => {
                let Ok(ask) = vault_entry_ask(checking.hooking.app, &handle) else {
                    return done(unavailable());
                };
                asking(log, ask, At::Hook(Box::new(HookAt::KeyVersion(checking))))
            }
            None => asking(String::new(), Vec::new(), At::Hook(Box::new(HookAt::Verify(checking)))),
        }
    }

    /// What the node said of a delivery's verification: `None` is that it could not read the vault or bundle store now.
    pub(crate) fn heard_hook_checked(&self, said: Option<bool>, checking: Checking) -> Turn {
        match said {
            Some(true) => {}
            Some(false) => return not_verified(),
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
        let (route, digest) = (checking.route.name.as_str(), sha256(event.as_bytes()).hex());
        let key = format!("{HOOK_KEYS}{route}/{digest}");
        let Some(record) = text_of(hooking, &one.id).and_then(|id| OpaqueId::parse(&id).ok()) else {
            return done(refused(Status::Malformed, "no_record_id"));
        };
        let mut request = Vec::new();
        for (field, part) in &one.inputs {
            let Some(value) = value_of(hooking, part) else {
                return done(refused(Status::Malformed, "malformed_body"));
            };
            request.extend(value.map(|value| (field.as_str().to_owned(), value)));
        }
        let (Ok(id), Some(actor)) = (
            OpaqueId::parse(checking.route.name.as_str()),
            actor_of(&one.record, record.as_str()),
        ) else {
            return done(unavailable());
        };
        let moving = Box::new(Moving {
            principal: Principal::verified(CallerKind::Hook, id, None),
            caller: None,
            read: Vec::new(),
            actor,
            request,
            set: one.record.clone(),
            record: record.to_string(),
            action: MoveOf::Action(one.action.clone()),
            key,
            conditions: Conditions {
                trace: trace_of(&hooking.headers),
                ..Conditions::default()
            },
            made: false,
            asked: None,
        });
        self.move_under(&checking.actors, checking.pointer.clone(), moving, hooking.now_ms)
    }
}

/// The route this app's bundle declares at this path, if it declares one.
fn route_at(app: &App, path: &str) -> Option<Route> {
    app.integrations.iter().find_map(|integration| match integration {
        Integration::Route(route) if same_path(route.path.as_str(), path) => Some(route.clone()),
        Integration::Route(_) | Integration::KeyHandle(_) | Integration::Destination(_) | Integration::Mark(_) => None,
    })
}

/// Whether every condition of this move holds of this delivery.
fn holds(hooking: &Hooking, one: &HookMove) -> bool {
    one.when
        .iter()
        .all(|condition| text_of(hooking, &condition.part).as_deref() == Some(condition.is.as_str()))
}

impl Checking {
    /// What the node checks, under the app the control actor of these actors' names is of.
    pub(crate) fn asked(&self) -> (String, &HookCheck) {
        (format!("{}{CONTROL_ACTOR}", self.actors), &self.check)
    }
}
