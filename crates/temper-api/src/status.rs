//! What the platform reads of the cluster (S-CLUSTER-07): `GET /status` for every app, each node and whether the cluster
//! is durable, and `GET /status/<app>` for one app, each with a `version`. With `?after=<version>` it answers once what
//! it says is no longer that, so nothing has to poll. An app has no other health answer.
//!
//! It reads the platform logs for which apps there are, and asks the node what each node holds, so reading it wakes no
//! app. One tenant's log that can't answer costs only that tenant's apps, and the answer names it (S-TENANT-05).
//!
//! The node's two asks come as [`Turn::Ask`], since all a shell does with a turn is move what it asks, and
//! [`Asking::of_the_node`](crate::Asking::of_the_node) says when what it asks of is the node that runs it. A shell holds
//! a wait until [`Asking::moved_by`](crate::Asking::moved_by) says what it heard can have moved it, and only then does it
//! go on, so a wait on what nothing moves costs no commit, no read and no wake-up (S-WORK-04).

use std::collections::BTreeMap;

use temper_ir::hash::sha256;
use temper_ir::scope::{AppId, TenantId};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Name, Value};
use temper_kernel::caller::platform_read;
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformRefusal, PlatformReply, app_in, field, tenant_in};
use temper_kernel::status::{AppReading, AppState, NodeCommit, NodeReport, cluster_is_durable, reading_of};

use crate::json::{object, quoted};
use crate::refusal::{Status, answer, of_platform, unavailable};
use crate::{ApiAnswer, ApiRequest, At, Turn, asking, done};

/// What an ask the node answers says of who it asks, which no actor is called.
const REPORTS_OF_THE_NODES: &str = "reports-of-the-nodes";
const CHANGE_OF_THE_STATUS: &str = "change-of-the-status";

/// What an ask asks of the node that runs this API, rather than of an actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAsk {
    /// What each node says of itself, which goes to [`Api::reported`](crate::Api::reported).
    Reports,
    /// To be told when what a status says may have moved, which goes to [`Api::changed`](crate::Api::changed).
    Change,
}

/// What a node hears that a wait may care about, as whoever runs the node is told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeHeard<'a> {
    /// This actor began to load, its start ended, its store gave up on it, it unloaded, or it was handed off.
    Start(&'a str),
    /// A commit of this actor is confirmed.
    Commit(&'a str),
    /// This node's program now serves the app whose actors' names start with this under another position of its control
    /// log: it adopted a deploy, or the pointer it read of one (S-EVOLVE-03).
    Adopted(&'a str),
    /// A node stopped or was lost, whatever it held going with it.
    NodeWent,
}

/// What a status's request asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusAsked {
    pub app: Option<AppId>,
    pub after: Option<String>,
    pub request: ApiRequest,
}

/// One app, as its tenant's log lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedApp {
    tenant: TenantId,
    log: String,
    app: AppId,
    readable_name: String,
    actors: String,
}

/// A tenant, as the cluster's log lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedTenant {
    tenant: TenantId,
    log: String,
}

/// How far a status has read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    asked: StatusAsked,
    /// The tenants still to read, the next one last.
    left: Vec<ListedTenant>,
    apps: Vec<ListedApp>,
    /// The tenants whose logs could not answer.
    unread: Vec<TenantId>,
    /// Every platform log it asked.
    logs: Vec<String>,
}

impl Reading {
    /// What each app it read starts the names of its actors with.
    pub(crate) fn app_prefixes(&self) -> Vec<String> {
        self.apps.iter().map(|app| app.actors.clone()).collect()
    }
}

/// A tenant whose log has been asked, with how far the status has read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantAsked {
    tenant: ListedTenant,
    reading: Box<Reading>,
}

/// A status that has not moved, waiting for what can move it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub(crate) request: ApiRequest,
    /// What the names of the actors of each app it says start with.
    apps: Vec<String>,
    /// The platform logs that say which apps there are.
    logs: Vec<String>,
}

impl Waiting {
    /// Only an app's actors move a status by starting and unloading: a read loads platform logs, so a wait hearing those
    /// would wake itself for ever.
    pub fn moved_by_start_of(&self, actor: &str) -> bool {
        self.apps.iter().any(|prefix| actor.starts_with(prefix.as_str()))
    }

    /// A commit moves the next due time of an actor of one of its apps, or says which apps there are.
    pub fn moved_by_commit_of(&self, actor: &str) -> bool {
        self.moved_by_start_of(actor) || self.logs.iter().any(|log| log == actor)
    }

    /// A node's adoption of one of its apps' pointers moves the bundle it serves and what every node has adopted.
    pub fn moved_by_adoption_of(&self, actors: &str) -> bool {
        self.apps.iter().any(|prefix| prefix == actors)
    }
}

/// What a status's next reply goes on from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusAt {
    Tenants(StatusAsked),
    AppsOf(TenantAsked),
    Reports(Box<Reading>),
    Change(Waiting),
}

impl StatusAt {
    /// What this ask asks of the node, if it asks the node.
    pub const fn of_the_node(&self) -> Option<NodeAsk> {
        match self {
            Self::Reports(_) => Some(NodeAsk::Reports),
            Self::Change(_) => Some(NodeAsk::Change),
            Self::Tenants(_) | Self::AppsOf(_) => None,
        }
    }
}

fn status_ask(actor: &str, body: Vec<u8>, at: StatusAt) -> Turn {
    asking(actor.to_owned(), body, At::Status(at))
}

/// Who is asking may: the first thing to read is which tenants there are.
pub fn first_ask(asked: StatusAsked) -> Turn {
    match platform_read(PlatformAction::ReadTenants, Vec::new()) {
        Some(body) => status_ask(CLUSTER_LOG, body, StatusAt::Tenants(asked)),
        None => done(unavailable()),
    }
}

/// The record of this name's fields, listed under this word of a read's fact.
fn listed<T>(
    fact: &BTreeMap<Name, Value>,
    word: &str,
    each: impl Fn(&SortedMap<Name, Value>) -> Option<T>,
) -> Option<Vec<T>> {
    let Value::List(lines) = fact.get(&Name::parse(word).ok()?)? else {
        return None;
    };
    lines
        .iter()
        .map(|line| {
            let Value::Record(fields) = line else {
                return None;
            };
            each(fields)
        })
        .collect()
}

fn value_of<'a>(fields: &'a SortedMap<Name, Value>, word: &str) -> Option<&'a Value> {
    fields.get(&Name::parse(word).ok()?)
}

fn text_in(fields: &SortedMap<Name, Value>, word: &str) -> Option<String> {
    let Value::Text(text) = value_of(fields, word)? else {
        return None;
    };
    Some(text.to_string())
}

/// The tenants' logs, then the node.
fn next_ask(mut reading: Box<Reading>) -> Turn {
    let Some(tenant) = reading.left.pop() else {
        return status_ask(REPORTS_OF_THE_NODES, Vec::new(), StatusAt::Reports(reading));
    };
    let log = tenant.log.clone();
    match platform_read(PlatformAction::ReadApps, Vec::new()) {
        Some(body) => status_ask(&log, body, StatusAt::AppsOf(TenantAsked { tenant, reading })),
        None => done(unavailable()),
    }
}

/// The log of this tenant, as the cluster's log lists its tenants.
pub(crate) fn log_of_tenant(fact: &BTreeMap<Name, Value>, tenant: TenantId) -> Option<String> {
    tenants_of(fact)?
        .into_iter()
        .find(|listed| listed.tenant == tenant)
        .map(|listed| listed.log)
}

fn tenants_of(fact: &BTreeMap<Name, Value>) -> Option<Vec<ListedTenant>> {
    listed(fact, field::TENANTS, |fields| {
        Some(ListedTenant {
            tenant: tenant_in(value_of(fields, field::TENANT)?)?,
            log: text_in(fields, field::LOG)?,
        })
    })
}

fn heard_tenants(asked: StatusAsked, reply: Option<PlatformReply>) -> Turn {
    let Some(PlatformReply::Found { fact, .. }) = reply else {
        return done(unavailable());
    };
    let Some(mut left) = tenants_of(&fact) else {
        return done(unavailable());
    };
    left.reverse();
    next_ask(Box::new(Reading {
        asked,
        left,
        apps: Vec::new(),
        unread: Vec::new(),
        logs: vec![CLUSTER_LOG.to_owned()],
    }))
}

/// A tenant that has been deleted has no apps and no status. One whose log can't say is named as that.
fn heard_apps(mut at: TenantAsked, reply: Option<PlatformReply>) -> Turn {
    let ListedTenant { tenant, log } = at.tenant;
    let apps = match reply {
        Some(PlatformReply::Found { fact, .. }) => listed(&fact, field::APPS, |fields| {
            Some(ListedApp {
                tenant,
                log: log.clone(),
                app: app_in(value_of(fields, field::APP)?)?,
                readable_name: text_in(fields, field::READABLE_NAME)?,
                actors: text_in(fields, field::ACTORS)?,
            })
        }),
        Some(PlatformReply::Refused {
            reason: PlatformRefusal::Gone,
            ..
        }) => Some(Vec::new()),
        Some(PlatformReply::Refused { .. } | PlatformReply::Applied { .. }) | None => None,
    };
    match apps {
        Some(apps) => at.reading.apps.extend(apps),
        None => at.reading.unread.push(tenant),
    }
    at.reading.logs.push(log);
    next_ask(at.reading)
}

/// What came of a platform log's read.
pub fn heard(at: StatusAt, reply: Option<&[u8]>) -> Turn {
    let reply = reply.and_then(|bytes| PlatformReply::from_bytes(bytes).ok());
    match at {
        StatusAt::Tenants(asked) => heard_tenants(asked, reply),
        StatusAt::AppsOf(at) => heard_apps(at, reply),
        StatusAt::Reports(_) | StatusAt::Change(_) => done(unavailable()),
    }
}

fn list_of(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

fn written(fields: &[(&str, String)]) -> String {
    String::from_utf8_lossy(&object(fields)).into_owned()
}

fn or_null<T>(value: Option<T>, write: impl Fn(T) -> String) -> String {
    value.map_or_else(|| "null".to_owned(), write)
}

fn node_written(node: &NodeCommit) -> String {
    written(&[
        ("node", node.node.to_string()),
        ("kernel_commit", quoted(node.commit.as_str())),
    ])
}

fn app_fields(app: &ListedApp, reading: &AppReading) -> Vec<(&'static str, String)> {
    let mut fields = vec![
        ("app", quoted(&app.app.as_value_text())),
        ("tenant", quoted(&app.tenant.as_value_text())),
        ("readable_name", quoted(&app.readable_name)),
        ("state", quoted(reading.state.word())),
    ];
    if let AppState::Failed { why } = reading.state {
        fields.push(("reason", quoted(why.word())));
    }
    let failed = reading
        .failed_actors
        .iter()
        .map(|one| written(&[("actor", quoted(&one.actor)), ("reason", quoted(one.why.word()))]));
    fields.push(("failed_actors", list_of(failed)));
    fields.push(("bundle", or_null(reading.bundle.as_deref(), quoted)));
    fields.push((
        "adopted_through",
        or_null(reading.adopted_through, |position| position.to_string()),
    ));
    fields.push(("next_due_ms", or_null(reading.next_due_ms, |ms| ms.to_string())));
    fields.push(("nodes", list_of(reading.holders.iter().map(node_written))));
    fields
}

/// This status's fields, or what stands in their place.
fn fields_of_status(reading: &Reading, nodes: &[NodeReport]) -> Result<Vec<(&'static str, String)>, ApiAnswer> {
    let read = |app: &ListedApp| app_fields(app, &reading_of(&app.actors, nodes));
    if let Some(wanted) = reading.asked.app {
        return match reading.apps.iter().find(|app| app.app == wanted) {
            Some(app) => Ok(read(app)),
            None if reading.unread.is_empty() => Err(of_platform(&PlatformRefusal::NoSuch)),
            None => Err(unavailable()),
        };
    }
    let apps = reading.apps.iter().map(|app| written(&read(app)));
    let each_node = nodes.iter().map(|node| {
        node_written(&NodeCommit {
            node: node.node,
            commit: node.commit.clone(),
        })
    });
    let unread = reading.unread.iter().map(|tenant| quoted(&tenant.as_value_text()));
    Ok(vec![
        ("apps", list_of(apps)),
        ("nodes", list_of(each_node)),
        ("durable", cluster_is_durable(nodes).to_string()),
        ("unread_tenants", list_of(unread)),
    ])
}

/// What can move what this status reads: for one app, that app and its tenant's log, and for the list, everything it read.
fn waiting_on(reading: &Reading) -> Waiting {
    let request = reading.asked.request.clone();
    if let Some(app) = reading.apps.iter().find(|app| Some(app.app) == reading.asked.app) {
        return Waiting {
            request,
            apps: vec![app.actors.clone()],
            logs: vec![app.log.clone()],
        };
    }
    Waiting {
        request,
        apps: reading.apps.iter().map(|app| app.actors.clone()).collect(),
        logs: reading.logs.clone(),
    }
}

/// What the status comes to, now that each node has spoken. It holds nothing that moves unless something it says has,
/// so its version says what changed and what did not.
pub fn reported(reading: &Reading, nodes: &[NodeReport]) -> Turn {
    let mut nodes = nodes.to_vec();
    nodes.sort_by_key(|node| node.node);
    let mut fields = match fields_of_status(reading, &nodes) {
        Ok(fields) => fields,
        Err(refused) => return done(refused),
    };
    let version = sha256(&object(&fields)).hex();
    if reading.asked.after.as_deref() == Some(version.as_str()) {
        return status_ask(CHANGE_OF_THE_STATUS, Vec::new(), StatusAt::Change(waiting_on(reading)));
    }
    fields.insert(0, ("version", quoted(&version)));
    done(answer(Status::Done, &fields))
}
