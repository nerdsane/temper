use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::claims::actor_name;
use temper_kernel::platform::{PlatformAction, app_in, tenant_in};

use crate::described::UNDER_THE_ALIAS;

const POST: &str = "POST";
const GET: &str = "GET";
const HEAD: &str = "HEAD";
const PUT: &str = "PUT";
const DELETE: &str = "DELETE";
const OPTIONS: &str = "OPTIONS";
const TENANTS: &str = "tenants";
const ISSUERS: &str = "issuers";
const AGENT_KINDS: &str = "agent-kinds";
const KEYS: &str = "keys";
const CAP: &str = "cap";
const BINDING: &str = "binding";
const APPS: &str = "apps";
const BUNDLES: &str = "bundles";
const RECORDS: &str = "tdata";
const DECISIONS: &str = "decisions";
/// Where a caller asks the node to simulate moves (S-READ-10): `/apps/{app}/simulations`.
const SIMULATIONS: &str = "simulations";
const VAULT: &str = "vault";
const HOOKS: &str = "hooks";
const GRANTS: &str = "grants";
const TAKE: &str = "take";
const HOLD: &str = "hold";
const SERVE: &str = "serve";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Describing {
    Metadata,
    OpenApi,
    Client,
    Sheet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    MakeTenant,
    /// A delivery to one of an app's inbound routes, by the path its bundle declares (S-DOOR-05). A delivery carries no
    /// credential, so the path names the tenant whose log holds the app.
    Hook {
        tenant: TenantId,
        app: AppId,
        path: String,
    },
    BindIssuer {
        tenant: TenantId,
    },
    /// The platform sets one part of a pair this tenant has bound, whole: its keys (S-AUTH-02) or its agent kinds
    /// (S-AUTH-08).
    ChangeBinding {
        tenant: TenantId,
        action: PlatformAction,
    },
    /// The platform reads back a pair this tenant has bound, by the `issuer` and `audience` its query names: its marks,
    /// kinds and cap (S-AUTH-08), never its keys.
    ReadBinding {
        tenant: TenantId,
    },
    MakeApp,
    ProposeBundle {
        app: AppId,
    },
    AskDecision {
        app: AppId,
    },
    WriteVaultKey {
        app: AppId,
        handle: String,
        tenant: Option<TenantId>,
        remove: bool,
    },
    ChangeGrant {
        app: AppId,
        gives: bool,
        tenant: Option<TenantId>,
    },
    /// The platform holds an app, or serves it again (S-EVOLVE-15): while it is held its timers wait.
    HoldApp {
        app: AppId,
        tenant: TenantId,
        release: bool,
    },
    /// The platform deletes an app (S-TENANT-09): its control actor decides it, and the tenant's platform log
    /// destroys its keys and retires its id.
    DeleteApp {
        app: AppId,
        tenant: TenantId,
    },
    ProposalOf {
        app: AppId,
        proposal: u64,
    },
    Move {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
        action: Name,
    },
    Create {
        app: AppId,
        set: Name,
        action: Name,
    },
    /// A blob field's upload: its bytes, for the one move of its record type that takes stored bytes (S-READ-08).
    Upload {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
    },
    /// Mints a short-lived, single-file upload credential (and optional browser origin grant) for one `PUT /$value`
    /// target (S-READ-08, S-DOOR-06).
    UploadGrant {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
    },
    /// CORS preflight (`OPTIONS`) on a declared `PUT /$value` upload route (S-READ-08, S-DOOR-06).
    UploadPreflight {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
    },
    /// A record's file, through the read authorization (S-READ-08).
    FileOf {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
        head: bool,
    },
    Described {
        app: AppId,
        what: Describing,
    },
    Commits {
        app: AppId,
        actor: ActorId,
    },
    List {
        app: AppId,
        set: Name,
    },
    /// The app's changes after a position of its index, held until there are some (S-READ-06, S-WORK-04).
    Events {
        app: AppId,
    },
    NotServedYet {
        app: AppId,
        what: &'static str,
    },
    Authorize,
    /// Moves run on a snapshot of the app, off the serving path, answering what the authorizer lets the caller read
    /// (S-READ-10).
    Simulate {
        app: AppId,
    },
    KernelRoutes,
    KernelOpenApi,
    KernelClient,
    Named {
        owner: String,
        readable: String,
        rest: String,
    },
    Status {
        app: Option<AppId>,
        after: Option<String>,
    },
    AppStatus {
        app: AppId,
        after: Option<String>,
    },
    Read {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
    },
    History {
        app: AppId,
        set: Name,
        record: String,
        actor: ActorId,
    },
}

impl Route {
    pub const fn app(&self) -> Option<AppId> {
        match self {
            Self::ProposeBundle { app }
            | Self::AskDecision { app }
            | Self::WriteVaultKey { app, .. }
            | Self::ChangeGrant { app, .. }
            | Self::HoldApp { app, .. }
            | Self::DeleteApp { app, .. }
            | Self::ProposalOf { app, .. }
            | Self::Move { app, .. }
            | Self::Hook { app, .. }
            | Self::Create { app, .. }
            | Self::Upload { app, .. }
            | Self::UploadGrant { app, .. }
            | Self::UploadPreflight { app, .. }
            | Self::FileOf { app, .. }
            | Self::Read { app, .. }
            | Self::Commits { app, .. }
            | Self::History { app, .. }
            | Self::Described { app, .. }
            | Self::List { app, .. }
            | Self::Events { app }
            | Self::NotServedYet { app, .. }
            | Self::Simulate { app }
            | Self::AppStatus { app, .. } => Some(*app),
            Self::Status { app, .. } => *app,
            Self::MakeTenant
            | Self::BindIssuer { .. }
            | Self::ChangeBinding { .. }
            | Self::ReadBinding { .. }
            | Self::MakeApp
            | Self::Authorize
            | Self::KernelRoutes
            | Self::KernelOpenApi
            | Self::KernelClient
            | Self::Named { .. } => None,
        }
    }
}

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

fn record_of(segment: &str) -> Option<(Name, String)> {
    let (set, rest) = segment.split_once('(')?;
    let id = rest.strip_suffix(')')?.strip_prefix('\'')?.strip_suffix('\'')?;
    let id = OpaqueId::parse(id).ok()?;
    Some((Name::parse(set).ok()?, id.to_string()))
}

fn action_named(id_of_app: &str, segment: &str) -> Option<Name> {
    let segment = decoded(segment)?;
    let under_id = || segment.strip_prefix(id_of_app)?.strip_prefix('.');
    Name::parse(segment.strip_prefix(UNDER_THE_ALIAS).or_else(under_id)?).ok()
}

pub fn actor_of(set: &Name, id: &str) -> Option<ActorId> {
    ActorId::new(&actor_name(set, id)).ok()
}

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

const fn under_a_record(segment: &str) -> Option<&'static str> {
    if segment.eq_ignore_ascii_case(OFFERED) {
        return Some("a record's offered moves");
    }
    None
}

fn get_route(segments: &[&str]) -> Option<Route> {
    match segments {
        [KERNEL, ROUTES] => Some(Route::KernelRoutes),
        [TENANTS, id, ISSUERS, BINDING] => Some(Route::ReadBinding {
            tenant: tenant_named(id)?,
        }),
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
                [RECORDS, EVENTS] => Some(Route::Events { app }),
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
                [RECORDS, record, what] if what.eq_ignore_ascii_case(VALUE) => {
                    let (set, id) = record_of(&decoded(record)?)?;
                    let actor = actor_of(&set, &id)?;
                    Some(Route::FileOf {
                        app,
                        set,
                        record: id,
                        actor,
                        head: false,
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

/// A route's path as a delivery names it under the app's hooks, each segment decoded.
fn hook_path(rest: &[&str]) -> Option<String> {
    rest.iter()
        .map(|segment| Some(format!("/{}", decoded(segment)?)))
        .collect()
}

fn post_route(segments: &[&str]) -> Option<Route> {
    match segments {
        [TENANTS] => Some(Route::MakeTenant),
        [TENANTS, id, ISSUERS] => Some(Route::BindIssuer {
            tenant: tenant_named(id)?,
        }),
        [TENANTS, id, ISSUERS, part @ (AGENT_KINDS | KEYS | CAP)] => Some(Route::ChangeBinding {
            tenant: tenant_named(id)?,
            action: match *part {
                KEYS => PlatformAction::RotateKeys,
                CAP => PlatformAction::SetCap,
                _ => PlatformAction::SetAgentKinds,
            },
        }),
        [APPS] => Some(Route::MakeApp),
        [APPS, id, BUNDLES] => Some(Route::ProposeBundle { app: app_named(id)? }),
        [APPS, id, DECISIONS] => Some(Route::AskDecision { app: app_named(id)? }),
        [APPS, id, SIMULATIONS] => Some(Route::Simulate { app: app_named(id)? }),
        [APPS, id, VAULT, handle] => Some(Route::WriteVaultKey {
            app: app_named(id)?,
            handle: decoded(handle)?,
            tenant: None,
            remove: false,
        }),
        [TENANTS, tenant, APPS, id, HOOKS, rest @ ..] if !rest.is_empty() => Some(Route::Hook {
            tenant: tenant_named(tenant)?,
            app: app_named(id)?,
            path: hook_path(rest)?,
        }),
        [TENANTS, tenant, APPS, id, VAULT, handle] => Some(Route::WriteVaultKey {
            app: app_named(id)?,
            handle: decoded(handle)?,
            tenant: Some(tenant_named(tenant)?),
            remove: false,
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
        [TENANTS, tenant, APPS, id, what @ (HOLD | SERVE)] => Some(Route::HoldApp {
            app: app_named(id)?,
            tenant: tenant_named(tenant)?,
            release: *what == SERVE,
        }),
        [APPS, id, RECORDS, record_segment, what] if what.eq_ignore_ascii_case(VALUE) => {
            let (set, record) = record_of(&decoded(record_segment)?)?;
            Some(Route::UploadGrant {
                app: app_named(id)?,
                actor: actor_of(&set, &record)?,
                set,
                record,
            })
        }
        [APPS, id, RECORDS, record_segment, action_segment] => move_route(id, record_segment, action_segment),
        [KERNEL, AUTHORIZE] => Some(Route::Authorize),
        [NAMED, ..] => named_route(segments),
        _ => None,
    }
}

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

pub fn route_of(method: &str, whole: &str) -> Option<Route> {
    let path = whole.split_once('?').map_or(whole, |(path, _)| path);
    let segments: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    if method == GET && (whole.starts_with(STATUS_PATH) || matches!(segments.as_slice(), [APPS, _, STATUS])) {
        return status_route(whole);
    }
    match method {
        GET => get_route(&segments),
        HEAD => match segments.as_slice() {
            [APPS, id, RECORDS, record, what] if what.eq_ignore_ascii_case(VALUE) => {
                let (set, id_of_record) = record_of(&decoded(record)?)?;
                let actor = actor_of(&set, &id_of_record)?;
                Some(Route::FileOf {
                    app: app_named(id)?,
                    set,
                    record: id_of_record,
                    actor,
                    head: true,
                })
            }
            [NAMED, _, _, RECORDS, record, what] if what.eq_ignore_ascii_case(VALUE) => {
                record_of(&decoded(record)?)?;
                named_route(&segments)
            }
            _ => None,
        },
        POST => post_route(&segments),
        PUT => match segments.as_slice() {
            [APPS, id, RECORDS, record, what] if what.eq_ignore_ascii_case(VALUE) => {
                let (set, id_of_record) = record_of(&decoded(record)?)?;
                Some(Route::Upload {
                    app: app_named(id)?,
                    actor: actor_of(&set, &id_of_record)?,
                    set,
                    record: id_of_record,
                })
            }
            _ => None,
        },
        OPTIONS => match segments.as_slice() {
            [APPS, id, RECORDS, record, what] if what.eq_ignore_ascii_case(VALUE) => {
                let (set, id_of_record) = record_of(&decoded(record)?)?;
                Some(Route::UploadPreflight {
                    app: app_named(id)?,
                    actor: actor_of(&set, &id_of_record)?,
                    set,
                    record: id_of_record,
                })
            }
            _ => None,
        },
        DELETE => match segments.as_slice() {
            [APPS, id, VAULT, handle] => Some(Route::WriteVaultKey {
                app: app_named(id)?,
                handle: decoded(handle)?,
                tenant: None,
                remove: true,
            }),
            [TENANTS, tenant, APPS, id, VAULT, handle] => Some(Route::WriteVaultKey {
                app: app_named(id)?,
                handle: decoded(handle)?,
                tenant: Some(tenant_named(tenant)?),
                remove: true,
            }),
            [TENANTS, tenant, APPS, id] => Some(Route::DeleteApp {
                app: app_named(id)?,
                tenant: tenant_named(tenant)?,
            }),
            _ => None,
        },
        _ => None,
    }
}
