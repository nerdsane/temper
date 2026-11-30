use std::collections::BTreeMap;

use temper_ir::hash::sha256;
use temper_ir::scope::{AppId, TenantId};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Name, Value};
use temper_kernel::caller::platform_read;
use temper_kernel::commit::Serving;
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::platform::{CLUSTER_LOG, PlatformAction, PlatformRefusal, PlatformReply, app_in, field, tenant_in};
use temper_kernel::status::{
    AppReading, AppServed, AppState, Missed, NodeCommit, NodeReport, OlderLife, cluster_is_durable, holds_any_of,
    reading_of,
};

use crate::json::{object, quoted};
use crate::refusal::{Status, answer, of_platform, unavailable};
use crate::{ApiAnswer, ApiRequest, At, Turn, asking, done};

const REPORTS_OF_THE_NODES: &str = "reports-of-the-nodes";
const CHANGE_OF_THE_STATUS: &str = "change-of-the-status";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeAsk {
    Reports,
    Change,
    /// Whether a delivery to an inbound route carries what its key signs (`HookCheck`), which only the node can say.
    Verify,
    /// The simulation program's answer to the ask's body (S-READ-10), which the node runs apart from every serving
    /// process (`ShellsNode::simulate`).
    Simulate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeHeard<'a> {
    Start(&'a str),
    Commit(&'a str),
    Adopted(&'a str),
    NodeWent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusMoved {
    Start(String),
    Commit(String),
    Adopted(String),
}

impl StatusMoved {
    #[must_use]
    pub fn as_heard(&self) -> NodeHeard<'_> {
        match self {
            Self::Start(actor) => NodeHeard::Start(actor),
            Self::Commit(actor) => NodeHeard::Commit(actor),
            Self::Adopted(actors) => NodeHeard::Adopted(actors),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusHeard {
    heard: u64,
    latest: Option<StatusMoved>,
}

impl StatusHeard {
    pub fn tell(&mut self, moved: StatusMoved) {
        self.heard = self.heard.saturating_add(1);
        self.latest = Some(moved);
    }

    #[must_use]
    pub const fn count(&self) -> u64 {
        self.heard
    }

    #[must_use]
    pub fn still_holds(&self, looked: u64, moved: &dyn Fn(&NodeHeard<'_>) -> bool) -> Option<u64> {
        let missed = self.heard > looked.saturating_add(1);
        let latest_moves = self.heard > looked && self.latest.as_ref().is_some_and(|one| moved(&one.as_heard()));
        (!missed && !latest_moves).then_some(self.heard)
    }
}

pub fn newly_served<'a>(before: &'a [AppServed], now: &'a [AppServed]) -> impl Iterator<Item = StatusMoved> + 'a {
    now.iter()
        .filter(|app| !before.contains(app))
        .map(|app| StatusMoved::Adopted(app.actors.clone()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusAsked {
    pub app: Option<AppId>,
    pub after: Option<String>,
    pub request: ApiRequest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedApp {
    tenant: TenantId,
    log: String,
    app: AppId,
    readable_name: String,
    actors: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ListedTenant {
    tenant: TenantId,
    log: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    asked: StatusAsked,
    left: Vec<ListedTenant>,
    apps: Vec<ListedApp>,
    unread: Vec<TenantId>,
    logs: Vec<String>,
}

impl Reading {
    pub(crate) fn app_prefixes(&self) -> Vec<String> {
        self.apps.iter().map(|app| app.actors.clone()).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantAsked {
    tenant: ListedTenant,
    reading: Box<Reading>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub(crate) request: ApiRequest,
    /// The apps it reads, by the prefix of their actors' names.
    pub(crate) apps: Vec<String>,
    logs: Vec<String>,
}

impl Waiting {
    pub fn moved_by_start_of(&self, actor: &str) -> bool {
        self.apps.iter().any(|prefix| actor.starts_with(prefix.as_str()))
    }

    pub fn moved_by_commit_of(&self, actor: &str) -> bool {
        self.moved_by_start_of(actor) || self.logs.iter().any(|log| log == actor)
    }

    pub fn moved_by_adoption_of(&self, actors: &str) -> bool {
        self.apps.iter().any(|prefix| prefix == actors)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointing {
    reading: Box<Reading>,
    nodes: Vec<NodeReport>,
    pointers: Vec<(String, Serving)>,
    left: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusAt {
    Tenants(StatusAsked),
    AppsOf(TenantAsked),
    Reports(Box<Reading>),
    Pointers(Box<Pointing>),
    Change(Waiting),
}

impl StatusAt {
    pub const fn of_the_node(&self) -> Option<NodeAsk> {
        match self {
            Self::Reports(_) => Some(NodeAsk::Reports),
            Self::Change(_) => Some(NodeAsk::Change),
            Self::Tenants(_) | Self::AppsOf(_) | Self::Pointers(_) => None,
        }
    }
}

fn status_ask(actor: &str, body: Vec<u8>, at: StatusAt) -> Turn {
    asking(actor.to_owned(), body, At::Status(at))
}

pub fn first_ask(asked: StatusAsked) -> Turn {
    match platform_read(PlatformAction::ReadTenants, Vec::new()) {
        Some(body) => status_ask(CLUSTER_LOG, body, StatusAt::Tenants(asked)),
        None => done(unavailable()),
    }
}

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

pub fn heard(at: StatusAt, reply: Option<&[u8]>) -> Turn {
    if let StatusAt::Pointers(pointing) = at {
        return heard_pointer(pointing, reply.and_then(|bytes| ControlReply::from_bytes(bytes).ok()));
    }
    let reply = reply.and_then(|bytes| PlatformReply::from_bytes(bytes).ok());
    match at {
        StatusAt::Tenants(asked) => heard_tenants(asked, reply),
        StatusAt::AppsOf(at) => heard_apps(at, reply),
        StatusAt::Reports(_) | StatusAt::Pointers(_) | StatusAt::Change(_) => done(unavailable()),
    }
}

fn heard_pointer(mut pointing: Box<Pointing>, reply: Option<ControlReply>) -> Turn {
    let asked = pointing.left.pop();
    match (asked, reply) {
        (Some(actors), Some(ControlReply::Pointer { bundle, position })) => {
            let adopted = Serving {
                bundle,
                control_position: position,
            };
            pointing.pointers.push((actors, adopted));
        }
        _ => return done(unavailable()),
    }
    next_pointer(pointing)
}

fn next_pointer(pointing: Box<Pointing>) -> Turn {
    let Some(actors) = pointing.left.last() else {
        return answered(&pointing.reading, &pointing.nodes, &pointing.pointers);
    };
    let Ok(body) = ControlRequest::Adopted.to_bytes() else {
        return done(unavailable());
    };
    let control = format!("{actors}{CONTROL_ACTOR}");
    status_ask(&control, body, StatusAt::Pointers(pointing))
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
    // What each actor's commits missed on the node with the latest word on it (S-CLUSTER-07): the latest, by its kind and
    // positions, and how many.
    let missed = reading.missed_actors.iter().filter_map(|(actor, heard)| {
        let latest = heard.latest?;
        let Missed::CheckpointSkipped { position, head_at } = latest;
        let latest = written(&[
            ("kind", quoted(latest.word())),
            ("position", position.to_string()),
            ("head_at", head_at.to_string()),
        ]);
        Some(written(&[
            ("actor", quoted(actor)),
            ("missed", latest),
            ("misses", heard.count.to_string()),
        ]))
    });
    fields.push(("missed_actors", list_of(missed)));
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
    // How the answering node looks at an older life of it for this app (S-EVOLVE-03): null until it was asked a
    // deploy's answer, and `left` "not listed" until a listing of the app came back whole.
    let older_life = |look: OlderLife| {
        written(&[
            (
                "left",
                look.left.map_or_else(|| quoted("not listed"), |left| left.to_string()),
            ),
            ("claimed", look.claimed.to_string()),
            ("older", look.older.to_string()),
            ("looking", look.looking.to_string()),
            ("older_work", look.older_work.to_string()),
        ])
    };
    fields.push(("older_life", or_null(reading.older_life, older_life)));
    fields
}

fn fields_of_status(
    reading: &Reading,
    nodes: &[NodeReport],
    pointers: &[(String, Serving)],
) -> Result<Vec<(&'static str, String)>, ApiAnswer> {
    let named = |app: &ListedApp| pointers.iter().find(|(actors, _)| *actors == app.actors);
    let pointer_of = |app: &ListedApp| named(app).map(|(_, adopted)| adopted);
    let read = |app: &ListedApp| app_fields(app, &reading_of(&app.actors, nodes, pointer_of(app)));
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

pub fn reported(reading: &Reading, nodes: &[NodeReport]) -> Turn {
    let mut nodes = nodes.to_vec();
    nodes.sort_by_key(|node| node.node);
    let read = |app: &&ListedApp| reading.asked.app.is_none_or(|wanted| app.app == wanted);
    let held_by_none = |app: &&ListedApp| !nodes.iter().any(|node| holds_any_of(node, &app.actors));
    let unheld = reading.apps.iter().filter(read).filter(held_by_none);
    let left = unheld.map(|app| app.actors.clone()).collect();
    next_pointer(Box::new(Pointing {
        reading: Box::new(reading.clone()),
        nodes,
        pointers: Vec::new(),
        left,
    }))
}

fn answered(reading: &Reading, nodes: &[NodeReport], pointers: &[(String, Serving)]) -> Turn {
    let mut fields = match fields_of_status(reading, nodes, pointers) {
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
