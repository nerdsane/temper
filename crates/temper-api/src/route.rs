//! What a request's method and path ask for. Anything else is an undeclared route, which is a typed refusal
//! (S-READ-03). No text from a path goes further than the checks here let it: an app's id is read as one, and a
//! record's id stays one segment of an actor's name, so a slash or a dot segment reaches no other scope.

use temper_ir::limits::HISTORY_PAGE;
use temper_ir::scope::{ActorId, AppId, TenantId};
use temper_ir::values::{Name, Value};
use temper_kernel::platform::{app_in, tenant_in};

const POST: &str = "POST";
const GET: &str = "GET";
/// What a tenant's route starts with, and what follows its id.
const TENANTS: &str = "tenants";
const ISSUERS: &str = "issuers";
const APPS: &str = "apps";
const BUNDLES: &str = "bundles";
const RECORDS: &str = "tdata";
const DECISIONS: &str = "decisions";
/// What follows a record's segment on its history's route, and what its query may say.
const HISTORY: &str = "history";
const AFTER: &str = "after";
const MOST: &str = "most";
/// What a bound action's name starts with, on a path whose namespace is the app's.
const NAMESPACE: &str = "App.";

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
    Move {
        app: AppId,
        /// A record's id, as a move names it.
        record: String,
        /// What its actor is called under its app.
        actor: ActorId,
        action: Name,
    },
    /// One record, read through its actor, or one page of its history.
    Read {
        app: AppId,
        set: Name,
        /// A record's id, as a read names it.
        record: String,
        /// What its actor is called under its app.
        actor: ActorId,
        page: Option<PageAsked>,
    },
}

/// What a read of a record's history asks for (S-READ-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageAsked {
    /// Where the last page left off, or none for the first page.
    pub after: Option<u64>,
    pub most: u64,
}

impl Route {
    /// The app this route names, if it names one.
    pub const fn app(&self) -> Option<AppId> {
        match self {
            Self::ProposeBundle { app }
            | Self::AskDecision { app }
            | Self::Move { app, .. }
            | Self::Read { app, .. } => Some(*app),
            Self::MakeTenant | Self::BindIssuer { .. } | Self::MakeApp => None,
        }
    }
}

/// What a path's segment says once its percent-encoding is read, if it reads as text.
fn decoded(segment: &str) -> Option<String> {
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
    app_in(&Value::Text(id.to_owned()))
}

fn tenant_named(id: &str) -> Option<TenantId> {
    tenant_in(&Value::Text(id.to_owned()))
}

/// `<Set>('<id>')`: the record's declared name and its id.
fn record_of(segment: &str) -> Option<(Name, String)> {
    let (set, rest) = segment.split_once('(')?;
    let id = rest.strip_suffix(')')?.strip_prefix('\'')?.strip_suffix('\'')?;
    Some((Name::parse(set).ok()?, id.to_owned()))
}

/// What a bound action's segment names, in the app's namespace.
fn action_named(segment: &str) -> Option<Name> {
    Name::parse(decoded(segment)?.strip_prefix(NAMESPACE)?).ok()
}

/// A move's route, whose record's actor is one segment under its app. Its name holds the set, which no id holds a
/// name's place in, so no two records of different sets share an actor.
fn move_route(id_of_app: &str, record_segment: &str, action_segment: &str) -> Option<Route> {
    let (set, id) = record_of(&decoded(record_segment)?)?;
    let actor = ActorId::new(&format!("{}-{id}", set.as_str())).ok()?;
    Some(Route::Move {
        app: app_named(id_of_app)?,
        record: id,
        actor,
        action: action_named(action_segment)?,
    })
}

/// A read's route, whose actor is named as a move's is.
fn read_route(id_of_app: &str, record_segment: &str, page: Option<PageAsked>) -> Option<Route> {
    let (set, id) = record_of(&decoded(record_segment)?)?;
    let actor = ActorId::new(&format!("{}-{id}", set.as_str())).ok()?;
    Some(Route::Read {
        app: app_named(id_of_app)?,
        set,
        record: id,
        actor,
        page,
    })
}

/// A history's route: its record's read, for the page its query asks. The query says where it starts and how many
/// moves it takes, each at most once and at least one move, or else this is no route.
fn history_route(id_of_app: &str, record_segment: &str, last_segment: &str) -> Option<Route> {
    let (word, query) = last_segment.split_once('?').unwrap_or((last_segment, ""));
    (word == HISTORY).then_some(())?;
    let (mut after, mut most) = (None, None);
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=')? {
            (AFTER, value) if after.is_none() => after = Some(value.parse().ok()?),
            (MOST, value) if most.is_none() => most = Some(value.parse().ok().filter(|most| *most > 0)?),
            _ => return None,
        }
    }
    let most = most.unwrap_or(HISTORY_PAGE.value().0);
    read_route(id_of_app, record_segment, Some(PageAsked { after, most }))
}

/// The route of this method and path, if it is one.
pub fn route_of(method: &str, path: &str) -> Option<Route> {
    let segments: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    if method == GET {
        return match segments.as_slice() {
            [APPS, app, RECORDS, record] => read_route(app, record, None),
            [APPS, app, RECORDS, record, last] => history_route(app, record, last),
            _ => None,
        };
    }
    if method != POST {
        return None;
    }
    match segments.as_slice() {
        [TENANTS] => Some(Route::MakeTenant),
        [TENANTS, id, ISSUERS] => Some(Route::BindIssuer {
            tenant: tenant_named(id)?,
        }),
        [APPS] => Some(Route::MakeApp),
        [APPS, id, BUNDLES] => Some(Route::ProposeBundle { app: app_named(id)? }),
        [APPS, id, DECISIONS] => Some(Route::AskDecision { app: app_named(id)? }),
        [APPS, id, RECORDS, record_segment, action_segment] => move_route(id, record_segment, action_segment),
        _ => None,
    }
}
