//! What a request's method and path ask for. Anything else is an undeclared route, which is a typed refusal
//! (S-READ-03). No text from a path goes further than the checks here let it: an app's id is read as one, and a
//! record's id stays one segment of an actor's name, so a slash or a dot segment reaches no other scope.

use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::platform::{app_in, tenant_in};

use crate::described::UNDER_THE_ALIAS;

const POST: &str = "POST";
const GET: &str = "GET";
const PUT: &str = "PUT";
/// What a tenant's route starts with, and what follows its id.
const TENANTS: &str = "tenants";
const ISSUERS: &str = "issuers";
const APPS: &str = "apps";
const BUNDLES: &str = "bundles";
const RECORDS: &str = "tdata";
const DECISIONS: &str = "decisions";
const VAULT: &str = "vault";
const GRANTS: &str = "grants";
const TAKE: &str = "take";
/// What the platform's read of the cluster is called, and what asks it for a change from a version it has seen.
const STATUS: &str = "status";
const STATUS_PATH: &str = "/status";
const AFTER: &str = "after=";
const KERNEL: &str = "api";
const NAMED: &str = "named";
const AUTHORIZE: &str = "authorize";
const ROUTES: &str = "routes";
const OPENAPI: &str = "openapi.json";
const CLIENT: &str = "client.py";
const METADATA: &str = "$metadata";
const SHEET: &str = "$sheet";
const COMMITS: &str = "$commits";
const EVENTS: &str = "$events";
const VALUE: &str = "$value";
const HISTORY: &str = "$history";
const OFFERED: &str = "$offered";

/// What a generated route under an app's path answers from what the app serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Describing {
    Metadata,
    OpenApi,
    Client,
    Sheet,
}

/// One of the routes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    MakeTenant,
    BindIssuer {
        tenant: TenantId,
    },
    MakeApp,
    ProposeBundle {
        app: AppId,
    },
    /// A caller's own ask for a pending decision (S-POLICY-06).
    AskDecision {
        app: AppId,
    },
    /// A person's write of one of the app's vault keys, whose body is the value (S-DOOR-03). The handle is the path's
    /// segment as it came, since a handle that names no key is this route's `no_such`, told only to a verified caller,
    /// and no undeclared route.
    WriteVaultKey {
        app: AppId,
        handle: String,
    },
    /// A caller the policy permits gives a grant, or takes one away (S-POLICY-03, S-POLICY-09); under a tenant's path,
    /// the platform, by the library's built-in statements.
    ChangeGrant {
        app: AppId,
        gives: bool,
        tenant: Option<TenantId>,
    },
    /// Where a proposal's admission stands.
    ProposalOf {
        app: AppId,
        proposal: u64,
    },
    Move {
        app: AppId,
        /// The set its path names.
        set: Name,
        /// A record's id, as a move names it.
        record: String,
        /// What its actor is called under its app.
        actor: ActorId,
        action: Name,
    },
    /// A first move whose path names no id: its caller and its key name it, so a repeat reaches the same actor
    /// (S-COMMIT-04).
    Create {
        app: AppId,
        set: Name,
        action: Name,
    },
    Described {
        app: AppId,
        what: Describing,
    },
    /// A range of one record's commits, its actor's, for an owner's tool (S-LOG-07).
    Commits {
        app: AppId,
        actor: ActorId,
    },
    /// One set's records.
    List {
        app: AppId,
        set: Name,
    },
    /// A route of the subset whose kernel part has not landed, which says so with a typed refusal: `docs/NOT-WIRED.md`
    /// says which unit brings it.
    NotServedYet {
        app: AppId,
        what: &'static str,
    },
    Authorize,
    /// The kernel's own list by route.
    KernelRoutes,
    KernelOpenApi,
    KernelClient,
    /// An app's readable name under its owner, and what follows it, which is redirected to the path with its id.
    Named {
        owner: String,
        readable: String,
        rest: String,
    },
    /// What the platform reads of the cluster, or of this app, or a wait for that to be other than this version.
    Status {
        app: Option<AppId>,
        after: Option<String>,
    },
    /// The same of one app, for a caller of its tenant whom the app's policy lets read its status (S-CLUSTER-07).
    AppStatus {
        app: AppId,
        after: Option<String>,
    },
    /// One record, read through its actor.
    Read {
        app: AppId,
        set: Name,
        /// A record's id, as a read names it.
        record: String,
        /// What its actor is called under its app.
        actor: ActorId,
    },
    /// One page of one record's history, read through its actor (S-READ-05).
    History {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
    },
}

impl Route {
    /// The app this route names, if it names one.
    pub const fn app(&self) -> Option<AppId> {
        match self {
            Self::ProposeBundle { app }
            | Self::AskDecision { app }
            | Self::WriteVaultKey { app, .. }
            | Self::ChangeGrant { app, .. }
            | Self::ProposalOf { app, .. }
            | Self::Move { app, .. }
            | Self::Create { app, .. }
            | Self::Read { app, .. }
            | Self::Commits { app, .. }
            | Self::History { app, .. }
            | Self::Described { app, .. }
            | Self::List { app, .. }
            | Self::NotServedYet { app, .. }
            | Self::AppStatus { app, .. } => Some(*app),
            Self::Status { app, .. } => *app,
            Self::MakeTenant
            | Self::BindIssuer { .. }
            | Self::MakeApp
            | Self::Authorize
            | Self::KernelRoutes
            | Self::KernelOpenApi
            | Self::KernelClient
            | Self::Named { .. } => None,
        }
    }
}

/// What a path's segment says once its percent-encoding is read, if it reads as text.
pub fn decoded(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::new();
    let mut at = 0_usize;
    while let Some(byte) = bytes.get(at) {
        if *byte == b'%' {
            let (from, to) = (
                at.saturating_add(1),
                at.saturating_add(1).saturating_add(size_of::<u16>()),
            );
            let digits = std::str::from_utf8(bytes.get(from..to)?).ok()?;
            out.push(u8::from_str_radix(digits, 16).ok()?);
            at = to;
        } else {
            out.push(*byte);
            at = at.saturating_add(1);
        }
    }
    String::from_utf8(out).ok()
}

fn app_named(id: &str) -> Option<AppId> {
    app_in(&Value::Text(id.into()))
}

fn tenant_named(id: &str) -> Option<TenantId> {
    tenant_in(&Value::Text(id.into()))
}

/// `<Set>('<id>')`: the record's declared name and its id. What is no id, empty, past `RECORD_ID` or holding a control
/// character, names no record, so its path is an undeclared route and no store is asked (S-IR-05).
fn record_of(segment: &str) -> Option<(Name, String)> {
    let (set, rest) = segment.split_once('(')?;
    let id = rest.strip_suffix(')')?.strip_prefix('\'')?.strip_suffix('\'')?;
    let id = OpaqueId::parse(id).ok()?;
    Some((Name::parse(set).ok()?, id.to_string()))
}

/// What a bound action's segment names, in the namespace of its app: its id, or the alias its `$metadata` gives that.
fn action_named(id_of_app: &str, segment: &str) -> Option<Name> {
    let segment = decoded(segment)?;
    let under_id = || segment.strip_prefix(id_of_app)?.strip_prefix('.');
    Name::parse(segment.strip_prefix(UNDER_THE_ALIAS).or_else(under_id)?).ok()
}

/// What a record's actor is called under its app, by the name the kernel knows it by.
pub fn actor_of(set: &Name, id: &str) -> Option<ActorId> {
    ActorId::new(&name_at_the_door(set, id)).ok()
}

/// A move's route.
fn move_route(id_of_app: &str, record_segment: &str, action_segment: &str) -> Option<Route> {
    let segment = decoded(record_segment)?;
    if !segment.contains('(') {
        return Some(Route::Create {
            app: app_named(id_of_app)?,
            set: Name::parse(&segment).ok()?,
            action: action_named(id_of_app, action_segment)?,
        });
    }
    let (set, id) = record_of(&segment)?;
    let actor = actor_of(&set, &id)?;
    Some(Route::Move {
        app: app_named(id_of_app)?,
        set,
        record: id,
        actor,
        action: action_named(id_of_app, action_segment)?,
    })
}

/// A read's route, whose actor is named as a move's is.
fn read_route(app: AppId, record_segment: &str) -> Option<Route> {
    let (set, id) = record_of(record_segment)?;
    let actor = actor_of(&set, &id)?;
    Some(Route::Read {
        app,
        set,
        record: id,
        actor,
    })
}

/// What a GET of one thing under a record's path asks, each of which has its own unit to come.
const fn under_a_record(segment: &str) -> Option<&'static str> {
    if segment.eq_ignore_ascii_case(OFFERED) {
        return Some("a record's offered moves");
    }
    if segment.eq_ignore_ascii_case(VALUE) {
        return Some("a blob's bytes");
    }
    None
}

fn get_route(segments: &[&str]) -> Option<Route> {
    match segments {
        [KERNEL, ROUTES] => Some(Route::KernelRoutes),
        [KERNEL, OPENAPI] => Some(Route::KernelOpenApi),
        [KERNEL, CLIENT] => Some(Route::KernelClient),
        [NAMED, ..] => named_route(segments),
        [APPS, id, rest @ ..] => {
            let app = app_named(id)?;
            let described = |what| Some(Route::Described { app, what });
            let not_yet = |what| Some(Route::NotServedYet { app, what });
            match rest {
                [METADATA] | [RECORDS, METADATA] => described(Describing::Metadata),
                [OPENAPI] => described(Describing::OpenApi),
                [CLIENT] => described(Describing::Client),
                [SHEET] => described(Describing::Sheet),
                [BUNDLES, proposal] => Some(Route::ProposalOf {
                    app,
                    proposal: proposal.parse().ok()?,
                }),
                [RECORDS, EVENTS] => not_yet("the app's event stream"),
                [RECORDS, one] => {
                    let one = decoded(one)?;
                    if one.contains('(') {
                        return read_route(app, &one);
                    }
                    Some(Route::List {
                        app,
                        set: Name::parse(&one).ok()?,
                    })
                }
                [RECORDS, record, COMMITS] => {
                    let (set, id) = record_of(&decoded(record)?)?;
                    let actor = actor_of(&set, &id)?;
                    Some(Route::Commits { app, actor })
                }
                [RECORDS, record, what] if what.eq_ignore_ascii_case(HISTORY) => {
                    let (set, id) = record_of(&decoded(record)?)?;
                    let actor = actor_of(&set, &id)?;
                    Some(Route::History {
                        app,
                        set,
                        record: id,
                        actor,
                    })
                }
                [RECORDS, record, what] => {
                    record_of(&decoded(record)?)?;
                    not_yet(under_a_record(what)?)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// A readable name's route, whose owner and name are one segment each.
fn named_route(segments: &[&str]) -> Option<Route> {
    let [_, owner, readable, rest @ ..] = segments else {
        return None;
    };
    Some(Route::Named {
        owner: decoded(owner)?,
        readable: decoded(readable)?,
        rest: rest.join("/"),
    })
}

fn post_route(segments: &[&str]) -> Option<Route> {
    match segments {
        [TENANTS] => Some(Route::MakeTenant),
        [TENANTS, id, ISSUERS] => Some(Route::BindIssuer {
            tenant: tenant_named(id)?,
        }),
        [APPS] => Some(Route::MakeApp),
        [APPS, id, BUNDLES] => Some(Route::ProposeBundle { app: app_named(id)? }),
        [APPS, id, DECISIONS] => Some(Route::AskDecision { app: app_named(id)? }),
        [APPS, id, VAULT, handle] => Some(Route::WriteVaultKey {
            app: app_named(id)?,
            handle: decoded(handle)?,
        }),
        [APPS, id, GRANTS] => Some(Route::ChangeGrant {
            app: app_named(id)?,
            gives: true,
            tenant: None,
        }),
        [APPS, id, GRANTS, TAKE] => Some(Route::ChangeGrant {
            app: app_named(id)?,
            gives: false,
            tenant: None,
        }),
        [TENANTS, tenant, APPS, id, GRANTS] => Some(Route::ChangeGrant {
            app: app_named(id)?,
            gives: true,
            tenant: Some(tenant_named(tenant)?),
        }),
        [TENANTS, tenant, APPS, id, GRANTS, TAKE] => Some(Route::ChangeGrant {
            app: app_named(id)?,
            gives: false,
            tenant: Some(tenant_named(tenant)?),
        }),
        [APPS, id, RECORDS, record_segment, action_segment] => move_route(id, record_segment, action_segment),
        [KERNEL, AUTHORIZE] => Some(Route::Authorize),
        [NAMED, ..] => named_route(segments),
        _ => None,
    }
}

/// A status's route. A version is what an answer wrote, in hex, and a request that names one no answer wrote is
/// answered at once, as a status that has moved from it.
fn status_route(path: &str) -> Option<Route> {
    let (path, after) = match path.split_once('?') {
        Some((path, query)) => (path, Some(query.strip_prefix(AFTER)?)),
        None => (path, None),
    };
    if after.is_some_and(|text| text.is_empty() || !text.bytes().all(|digit| digit.is_ascii_hexdigit())) {
        return None;
    }
    let segments: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    let after = after.map(str::to_owned);
    let app = match segments.as_slice() {
        [STATUS] => None,
        [STATUS, id] => Some(app_named(id)?),
        [APPS, id, STATUS] => {
            return Some(Route::AppStatus {
                app: app_named(id)?,
                after,
            });
        }
        _ => return None,
    };
    Some(Route::Status { app, after })
}

/// The route of this method and whole path, if it is one: a query of its own is a status's, and any other is read as a
/// request's options.
pub fn route_of(method: &str, whole: &str) -> Option<Route> {
    let path = whole.split_once('?').map_or(whole, |(path, _)| path);
    let segments: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    if method == GET && (whole.starts_with(STATUS_PATH) || matches!(segments.as_slice(), [APPS, _, STATUS])) {
        return status_route(whole);
    }
    match method {
        GET => get_route(&segments),
        POST => post_route(&segments),
        PUT => match segments.as_slice() {
            [APPS, id, RECORDS, record, VALUE] => {
                record_of(&decoded(record)?)?;
                Some(Route::NotServedYet {
                    app: app_named(id)?,
                    what: "a blob's upload",
                })
            }
            _ => None,
        },
        _ => None,
    }
}
