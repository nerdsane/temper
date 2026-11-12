//! No answer or commit crosses a tenant, and a message stays inside its sender's tenant: an observer's reading of part
//! of S-TENANT-07 and of S-WORK-06's "addressed to an app of the same tenant". It names no SPEC promise in `covers()`
//! yet, as the suite's other invariants name none until a plant shows each failing and is filed so that its verdict
//! is this invariant's: its plant, a record id that is a whole runtime name taken as that name at the send (in
//! `temper-host`'s `name_under`), fails the storm through `messages` below, and no plant yet shows `answers` or
//! `commits` failing.
//!
//! An observer sees three things here, and judges each by the tenant of the actor it belongs to, which is the tenant
//! the runtime holds that actor under (S-TENANT-01's one door, `mint_running`, read as the runtime's name says):
//!
//! - an answer the one client heard from an actor of tenant T names no other tenant that its own request did not;
//! - a commit in a log of tenant T, as any node serves it, read no platform log but T's own and the cluster's; and
//!   one no message caused names no other tenant that neither a request sent to that actor, nor the actor's own name,
//!   nor a message its log took named, read in the rows as the node serves them;
//! - a commit a message caused in an actor of tenant T has a key that a served sender's commit holds among its
//!   follow-on keys, and some such sender is in T.
//!
//! A tenant is known by the actors an observer sees under it, and its id is looked for as the runtime writes it, by the
//! runtime's own functions: in a name (`tenant_key_prefix`) and as a value's text (`as_value_text`). The cluster's own
//! log belongs to no tenant, and an actor whose name names no scope is in none; nothing here judges either.
//!
//! What it passes, as an observer of text and keys can't see it: a crossing that carries no tenant's id (a shared map
//! or cache keyed by less than the scope), telemetry, two apps of one tenant, a move by one tenant's caller in
//! another's actor, a message whose sender's log no node serves at that step, and a tenant id with more leading zero
//! digits than half its width written as a value. Not here yet: that a deleted tenant's or an erased user's key reads
//! nowhere (S-TENANT-09, S-LOG-08), which waits until the simulated node runs serve's Vault and its key table (the
//! lead's row for A2).
//!
//! A log a look can't read, whatever failed, and every log of a node whose disk a fault changed where it lay (which
//! shows nothing of what a commit left), is deferred, never skipped (scenarios/suite/unread.rs): read again at every
//! later look and judged whole, beside every log that look reads, at the first that reads it; at the run's end, after
//! the quiet phase, one still unread breaks this, a log that left its node before a read of it there succeeded among
//! them. Every look reads, whether or not it sees two tenants to judge. Known gap: a commit compaction takes from a log
//! before any look reads it is never seen.
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::principal::Cause;
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{RunningScope, ScopeHandle, TenantId, TenantScope, mint_running};
use temper_sim::Event;

use super::invariant::{Broken, Invariant, Observed, Sees, Snapshot, SpecId};
use super::unread::Unread;

#[derive(Debug, Default)]
pub struct NoTenantCrossed {
    unread: Unread,
}

/// A tenant, by the bits of its id.
type Tenant = u128;
/// One node's log of one actor as it serves it: the node, the actor, and each row as the node holds it with the commit
/// it reads as.
type Served = (u64, String, Vec<(Vec<u8>, CommitRecord)>);

/// The tenant the runtime holds this actor under, if its name names a scope.
fn handle_of(actor: &str) -> Option<ScopeHandle<TenantScope>> {
    match mint_running(actor).ok()? {
        RunningScope::Actor(handle) => Some(handle.app().tenant()),
        RunningScope::PlatformLog(handle) => Some(handle),
    }
}
fn tenant_of(actor: &str) -> Option<Tenant> {
    handle_of(actor).map(|handle| handle.scope().tenant().bits())
}

/// How the runtime writes a tenant's id: in the names under it, and as a value's text.
struct Written {
    name: String,
    value: String,
}

impl Written {
    fn of(handle: &ScopeHandle<TenantScope>) -> Self {
        Self {
            name: handle.tenant_key_prefix(),
            value: handle.scope().tenant().as_value_text(),
        }
    }

    /// Whether these bytes hold this tenant's id, either way. A value's text drops an id's leading zeros, so it is
    /// short only for an id with many, which could stand in other text by chance: such a text, under half the hex
    /// digits the id's width holds (two a byte, so as many as its bytes), is read only as a name.
    fn in_bytes(&self, bytes: &[u8]) -> bool {
        let holds = |text: &str| bytes.windows(text.len()).any(|window| window == text.as_bytes());
        holds(&self.name) || (self.value.len() >= size_of::<TenantId>() && holds(&self.value))
    }
}

/// The reply an ask heard, if it was answered.
fn reply_of(ended: Option<&Event>) -> Option<&[u8]> {
    match ended {
        Some(Event::Answered { reply, .. }) => Some(reply),
        _ => None,
    }
}

impl NoTenantCrossed {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// Every tenant an observer can tell is there, and how the runtime writes it: each one an actor a client asked of,
    /// or a node holds, is under.
    fn tenants(seen: &dyn Sees) -> BTreeMap<Tenant, Written> {
        let mut actors: Vec<String> = seen.actors().to_vec();
        for node in seen.nodes() {
            actors.extend(seen.held(node));
        }
        let handles = actors.iter().filter_map(|actor| handle_of(actor));
        handles
            .map(|handle| (handle.scope().tenant().bits(), Written::of(&handle)))
            .collect()
    }

    /// Each node's log of each actor it holds, as the node serves it now, a message's receiver included, which no
    /// client may have asked of, and each one an earlier look could not read: each row as the node holds it, and the
    /// commit it reads as. A read that fails, whatever failed, and a node whose disk a fault changed, which shows nothing
    /// a commit left, are kept for a later look (`Unread::look`).
    fn served(&self, seen: &dyn Sees) -> Result<Vec<Served>, Broken> {
        let no_look = |node| {
            seen.disk_damaged(node).then(|| {
                format!("node {node}'s disk was changed by a fault where it lay, so its rows show nothing of what a commit left")
            })
        };
        let mut logs = vec![];
        for (node, actor, rows) in self.unread.look(seen, no_look).map_err(|why| self.broken(why))? {
            let mut log = Vec::with_capacity(rows.len());
            for (_, row) in rows {
                let commit = CommitRecord::from_row(&row).map_err(|why| {
                    self.broken(format!(
                        "{actor} on node {node}: a row of its log does not read: {why:?}"
                    ))
                })?;
                log.push((row, commit));
            }
            logs.push((node, actor, log));
        }
        Ok(logs)
    }

    /// No answer of an actor of one tenant names another, unless its request did.
    fn answers(&self, seen: &dyn Sees, tenants: &BTreeMap<Tenant, Written>) -> Result<(), Broken> {
        for heard in seen.heard() {
            let (Some(own), Some(reply)) = (tenant_of(&heard.actor), reply_of(heard.ended.as_ref())) else {
                continue;
            };
            let other = tenants
                .iter()
                .find(|(other, written)| **other != own && written.in_bytes(reply) && !written.in_bytes(&heard.body));
            if let Some((other, _)) = other {
                return Err(self.broken(format!(
                    "{}'s answer names tenant {other:x}, which its request did not, and it is tenant {own:x}'s",
                    heard.actor
                )));
            }
        }
        Ok(())
    }

    /// No commit of one tenant read another's platform log; and none that no message caused names another tenant that
    /// neither a request sent to its actor, nor its actor's own name, nor a message its log took named. A caller may
    /// give an id that holds another tenant's name, which the runtime then holds under the caller's own scope, so that
    /// text comes into an actor by a request, by its name or by a message, and a fire or an intent may carry it on from
    /// its actor's own state. A message's commit is judged by who sent it, in `messages`, not by the text it carries.
    fn commits(&self, seen: &dyn Sees, logs: &[Served], tenants: &BTreeMap<Tenant, Written>) -> Result<(), Broken> {
        let sent = seen.sent();
        for (node, actor, log) in logs {
            let Some(own) = tenant_of(actor) else { continue };
            let asked: Vec<&[u8]> = sent
                .iter()
                .filter(|heard| heard.actor == *actor)
                .map(|heard| heard.body.as_slice())
                .collect();
            let by_message: Vec<&[u8]> = log
                .iter()
                .filter(|(_, commit)| commit.cause.of_move() == Some(Cause::Message))
                .map(|(row, _)| row.as_slice())
                .collect();
            for (row, commit) in log {
                let at = commit.position;
                if let Some(read) = commit
                    .platform_positions
                    .iter()
                    .find(|read| read.log != CLUSTER_LOG && tenant_of(&read.log) != Some(own))
                {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: its commit at {at} read {} at {}, which is not tenant {own:x}'s",
                        read.log, read.position
                    )));
                }
                if commit.cause.of_move() == Some(Cause::Message) {
                    continue;
                }
                let other = tenants.iter().find(|(other, written)| {
                    **other != own
                        && written.in_bytes(row)
                        && !written.in_bytes(actor.as_bytes())
                        && !asked.iter().any(|body| written.in_bytes(body))
                        && !by_message.iter().any(|taken| written.in_bytes(taken))
                });
                if let Some((other, _)) = other {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: its commit at {at} names tenant {other:x}, which no request sent to it, \
                         its name or a message it took named, and it is tenant {own:x}'s"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Every commit a message caused was sent from its own tenant: its key is a follow-on key of a sender's commit, as
    /// that sender's log holds it, and one such sender is in its tenant.
    fn messages(&self, logs: &[Served]) -> Result<(), Broken> {
        let mut senders: BTreeMap<&CommitKey, BTreeSet<Option<Tenant>>> = BTreeMap::new();
        for (_, actor, log) in logs {
            for (_, commit) in log {
                for key in &commit.follow_on_keys {
                    senders.entry(key).or_default().insert(tenant_of(actor));
                }
            }
        }
        for (node, actor, log) in logs {
            let Some(own) = tenant_of(actor) else { continue };
            for (_, commit) in log {
                if commit.cause.of_move() != Some(Cause::Message) {
                    continue;
                }
                let Some(from) = senders.get(&commit.key) else {
                    // A sender whose log no node serves now, or an actor no client asked of, is not seen: nothing is
                    // judged of what it sent.
                    continue;
                };
                if !from.contains(&Some(own)) {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: its commit at {} took a message only senders outside tenant {own:x} \
                         sent: {from:x?}",
                        commit.position
                    )));
                }
            }
        }
        Ok(())
    }
}

impl Invariant for NoTenantCrossed {
    fn name(&self) -> &'static str {
        "no_tenant_crossed"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        self.look(seen)
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(seen)?;
        self.unread.none_left().map_err(|why| self.broken(why))
    }
}

impl NoTenantCrossed {
    /// One look. Every look reads, so a log kept unread is read again at it whatever this look can judge.
    fn look(&self, seen: &dyn Sees) -> Result<(), Broken> {
        let logs = self.served(seen)?;
        let tenants = Self::tenants(seen);
        if tenants.len() < 2 {
            return Ok(());
        }
        self.answers(seen, &tenants)?;
        self.commits(seen, &logs, &tenants)?;
        self.messages(&logs)
    }
}
