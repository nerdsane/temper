//! No answer or commit crosses a tenant, and a message stays inside its sender's tenant: an observer's reading of part
//! of S-TENANT-07 and of S-WORK-06's "addressed to an app of the same tenant". It names no SPEC promise in `covers()`
//! yet, as the suite's other invariants name none until a plant shows each failing and is filed so that its verdict
//! is this invariant's: its plant, a record id that is a whole runtime name taken as that name at the send (in
//! `temper-host`'s `name_under`), fails the storm through `messages` below, and no plant yet shows `answers` or
//! `commits` failing.
//!
//! An observer sees three things here, and judges each by the tenant of the actor it belongs to, which is the tenant
//! the runtime holds that actor under (S-TENANT-01's scope parser, `mint_running`, read as the runtime's name says):
//!
//! - an answer the one client heard from an actor of tenant T names no other tenant that neither its own request nor
//!   one the client sent that actor before it named: a request's text the actor holds may come back in a later
//!   answer, a read's or a move's (tenants storm seed 100: a runner's desk, named by an earlier move, in its answer);
//!   of an app's index, one the client sent any actor of its app before, as its lists answer with its app's records;
//! - a commit in a log of tenant T, as any node serves it, read no platform log but T's own and the cluster's; and
//!   one no message caused names no other tenant that neither a request sent to that actor, nor the actor's own name,
//!   nor a message its log took named, nor, for an app's index actor, the source of a copy it writes (the actor of its
//!   app and the position its copy names beside its fields, `FED_FROM`): what that actor's rows kept to that position
//!   name, read in the rows as the node serves them. An index takes its rows by its node's feed from its own app's
//!   records (S-READ-04, `IndexFeed` and the catch-up pass in temper-host's node_task): asks that are not the one
//!   client's and commits no message caused, whose body is a record's own row, so a tenant's id a request gave a record
//!   comes into its index with that row, and that record's own commit is judged by the request that sent it;
//! - a commit a message caused in an actor of tenant T has a key that a served sender's commit holds among its
//!   follow-on keys, and some such sender is in T.
//!
//! A tenant is known by the actors an observer sees under it, and its id is looked for as the runtime writes it, by the
//! runtime's own functions: in a name (`tenant_key_prefix`) and as a value's text (`as_value_text`). The cluster's own
//! log belongs to no tenant, and an actor whose name names no scope is in none; nothing here judges either.
//!
//! What it passes, as an observer of text and keys can't see it: a crossing that carries no tenant's id (a shared map
//! or cache keyed by less than the scope), telemetry, two apps of one tenant, a move by one tenant's caller in
//! another's actor, a message whose sender's log no node serves at that step, an index commit that names a tenant one
//! of its copies' sources named but under another of the commit's copies (a commit is held to its copies' sources
//! together, not copy by copy), and a tenant id with more leading zero digits than half its width written as a value.
//! Not here yet: that a deleted tenant's or an erased user's key reads nowhere (S-TENANT-09, S-LOG-08), which waits
//! until the simulated node runs serve's Vault and its key table (the lead's row for A2).
//!
//! A log a look can't read, whatever failed, and every log of a node whose disk a fault changed where it lay (which
//! shows nothing of what a commit left), is deferred, never skipped (scenarios/suite/unread.rs): read again at every
//! later look and judged whole, beside every log that look reads, at the first that reads it; at the run's end, after
//! the quiet phase, one still unread breaks this, a log that left its node before a read of it there succeeded among
//! them. Every look reads, whether or not it sees two tenants to judge. Known gap: a commit compaction takes from a log
//! before any look reads it is never seen.
//!
//! A look reads every log as it did, and judges each thing once where what it is judged by can't change: what it carries
//! to the next is what later looks need. Each finished ask is read once, at the first look that sees it (what the client
//! heard is only ever added to, `HeardLog`), for each tenant some
//! look has told is there, as it was written then: whether its answer names that tenant where its request did not, and
//! whether its request names it. A tenant is kept by its id and how the runtime wrote it, so one written another way at
//! a later look is another to look for; one first told at a later look is looked for in every ask read before. Each
//! node's log of an actor keeps the rows a look read, each with the commit it reads as, the first platform log of another
//! tenant it read, and each tenant kept that it names; a later look that reads those same rows first reads only the rows
//! past them, and one that reads them with the rows before a checkpoint taken out (S-LOG-10) keeps those it read before
//! (`walk_goes_on`), so a message or a copy's source the trim took out still counts; any other change reads the rows
//! again from the first.
//! What a look judges is then what it judged before: the first answer, in the order heard, that names a
//! tenant told at this look, as this look writes it; and each log read now, row by row, against the tenants told now,
//! what was sent to its actor so far, the asks going now among it, and what the messages in its log as read now named.
//! While the run goes on a look reads, after each transition, each log a commit or a restore of it changed (decision
//! 208: `Seen::shown`), and judges those; where the tenants told differ from those it last judged every log under, it
//! judges again every log it kept of an actor a node has a place for, as a look after every step judged every log; a
//! message's senders are read from every such log; and at the run's end it reads and judges every log.
//!
//! It says how much it judged, for the seed's report (`judged`): the client's finished asks whose answers it held to the
//! tenants told, the commits it held to their tenant, and the commits of messages it held to their senders' tenant, each
//! once by its actor and position, at looks that told two tenants or more.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::kinds::principal::Cause;
use temper_ir::kinds::record::KERNEL_COMMIT_ACTION;
use temper_ir::values::{Name, Value};
use temper_kernel::claims::{ClaimFact, give_ups_in};
use temper_kernel::commit::index::is_index_actor;
use temper_kernel::commit::{CommitKey, CommitRecord, WrittenRecord};
use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{RunningScope, ScopeHandle, TenantId, TenantScope, mint_running};
use temper_sim::Event;

use super::invariant::{
    Broken, Heard, HeardSoFar, Invariant, Observed, Seen, Sees, Snapshot, SpecId, checkpoints_of, decoded_row,
    log_position, walk_goes_on,
};
use super::unread::Unread;

#[derive(Debug, Default)]
pub struct NoTenantCrossed {
    unread: Unread,
    kept: RefCell<Carried>,
}

/// A tenant, by the bits of its id.
type Tenant = u128;

/// What a look carries to the next.
#[derive(Debug, Default)]
struct Carried {
    /// Each tenant some look has told is there, as written then, by the place it was first told at.
    told: Vec<TenantSeen>,
    /// The place in `told` of each tenant told, by its id and how it was written.
    places: BTreeMap<(Tenant, Written), usize>,
    /// The client's finished asks read so far.
    heard: HeardSoFar,
    /// Each actor an ask was sent to, finished or still going, and each tenant told (by its place) that one of those
    /// asks' requests names, with the earliest moment one naming it was sent (`Heard::sent_at`).
    asked: BTreeMap<String, BTreeMap<usize, usize>>,
    /// Each node's log of each actor, as a look last read it (`RowRead`), by the node, then the actor.
    logs: BTreeMap<u64, BTreeMap<String, Vec<RowRead>>>,
    /// The tenant each actor's name looked up so far names, and how the runtime writes it, if its name names a scope.
    named: BTreeMap<String, Option<(Tenant, Written)>>,
    /// What it judged, each once: how many of the client's finished asks it held to the tenants told, and each commit,
    /// by its actor and position, it held to its tenant, and each of a message it held to its senders' tenant.
    answers_judged: usize,
    commits_judged: BTreeSet<(String, u64)>,
    messages_judged: BTreeSet<(String, u64)>,
    /// The tenants told, by their places, when a look last judged every log it kept of an actor a node has a place for:
    /// a look whose tenants told differ judges every such log again, as a look after every step judged every log.
    judged_under: Option<BTreeMap<Tenant, usize>>,
    /// Each node's log of an actor, as kept, with a commit of a message whose key no kept sender's log held when it was
    /// last judged: its messages are judged again at every look while a node has a place for it, as a sender's log read
    /// after its receiver took the message holds it then, as a look after every step held every log to every sender.
    unsent: BTreeSet<ReadNow>,
}

/// A tenant some look has told is there: its id, how it was written, and the first of the client's finished asks read
/// so far whose answer names it so, of an actor of another tenant whose request did not.
#[derive(Debug)]
struct TenantSeen {
    tenant: Tenant,
    written: Written,
    first_answer: Option<usize>,
}

/// One row of a node's log of an actor as a look read it: the row as the node holds it, the commit it reads as, the
/// first platform log it read that is neither the cluster's nor its actor's tenant's, and each tenant told (by its place)
/// that its bytes name.
#[derive(Debug)]
struct RowRead {
    row: (Vec<u8>, Vec<u8>),
    commit: CommitRecord,
    crossed_read: Option<usize>,
    names: BTreeSet<usize>,
}

/// One node's log of one actor read now, by the node and the actor: its rows as read are kept (`Carried::logs`).
type ReadNow = (u64, String);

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

/// The prefix the runtime holds this index actor's app's actors under, if the runtime holds it as an app's index.
fn index_of(actor: &str) -> Option<String> {
    let running = mint_running(actor).ok()?;
    match &running {
        RunningScope::Actor(handle) if is_index_actor(Some(&running)) => Some(handle.app().app_key_prefix()),
        _ => None,
    }
}

/// The source an index's copy names beside its fields, under the name no app may declare (temper-kernel commit/index.rs
/// `copy_of`, `FED_FROM`, `KERNEL_COMMIT_ACTION`): a copy is a kernel record holding the copied record's fields as its
/// `row`, and the source, its actor and the position there it reflects, is among those fields.
fn source_of(copy: &WrittenRecord) -> Option<(String, u64)> {
    if copy.record.as_str() != KERNEL_COMMIT_ACTION {
        return None;
    }
    let part = |fields: &[(Name, Value)], name: &str| {
        fields
            .iter()
            .find(|(held, _)| held.as_str() == name)
            .map(|(_, value)| value.clone())
    };
    let Value::Record(row) = copy.fields.get(&Name::parse("row").ok()?)? else {
        return None;
    };
    let row = row.clone().into_entries();
    let Some(Value::Record(source)) = part(&row, KERNEL_COMMIT_ACTION) else {
        return None;
    };
    let source = source.into_entries();
    let (Some(Value::Text(actor)), Some(Value::Int(position))) = (part(&source, "actor"), part(&source, "position"))
    else {
        return None;
    };
    Some((actor.as_str().to_owned(), u64::try_from(position.small()?).ok()?))
}

/// The kernel's word for the fact an index's commit says where an actor's files stood by (temper-kernel
/// commit/index.rs `word::PLACE`, facts.rs `Fact::IndexPlace`).
const INDEX_PLACE: &str = "index_place";

/// The kernel's word for the fact an index's commit says it has seen all of an actor of its app by, one with no row of
/// the index's record type (temper-kernel commit/index.rs `word::REACHED`, facts.rs `Fact::IndexReached`).
const INDEX_REACHED: &str = "index_reached";

/// The actor an index's own entry names (temper-kernel commit/index.rs `stored_at_entry`, `reached_entry`): an
/// `index_place` fact saying where its files stood, or an `index_reached` fact saying the index has seen all of it,
/// each with the actor's name as its id and in its `actor` field.
fn stored_at_of(entry: &WrittenRecord) -> Option<String> {
    if entry.record.as_str() != INDEX_PLACE && entry.record.as_str() != INDEX_REACHED {
        return None;
    }
    let Value::Text(actor) = entry.fields.get(&Name::parse("actor").ok()?)? else {
        return None;
    };
    Some(actor.as_str().to_owned())
}

/// How the runtime writes a tenant's id: in the names under it, and as a value's text.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

/// Whether a request to this ask's actor that names the tenant told at `place` was sent no later than this ask was, this
/// ask's own among them, so its answer may name that tenant. An app's index answers with its app's records as its feed
/// gave them (S-READ-04), so of an index's ask, a request to any actor of its app counts: a tenant's id a request gave
/// one of its records comes back in the index's lists (a desk named by another tenant's whole runtime name, at the
/// S-TENANT-07 reach, listed by its app's index).
fn given(asked: &BTreeMap<String, BTreeMap<usize, usize>>, one: &Heard, place: usize) -> bool {
    let sent_in_time = |of: &BTreeMap<usize, usize>| of.get(&place).is_some_and(|sent| *sent <= one.sent_at);
    if asked.get(&one.actor).is_some_and(sent_in_time) {
        return true;
    }
    index_of(&one.actor).is_some_and(|app| {
        asked
            .iter()
            .any(|(actor, of)| actor.starts_with(&app) && sent_in_time(of))
    })
}

/// This finished ask's answer names this tenant, so written, which its request did not, and its actor is of another
/// tenant.
fn answer_names(heard: &Heard, (tenant, written): (Tenant, &Written)) -> bool {
    let (Some(own), Some(reply)) = (tenant_of(&heard.actor), reply_of(heard.ended.as_ref())) else {
        return false;
    };
    tenant != own && written.in_bytes(reply) && !written.in_bytes(&heard.body)
}

impl Carried {
    /// The tenant this actor's name names and how the runtime writes it, looked up once.
    fn named(&mut self, actor: &str) -> Option<(Tenant, Written)> {
        if let Some(named) = self.named.get(actor) {
            return named.clone();
        }
        let named = handle_of(actor).map(|handle| (handle.scope().tenant().bits(), Written::of(&handle)));
        self.named.insert(actor.to_owned(), named.clone());
        named
    }

    /// The tenant this actor's name is under, looked up once.
    fn tenant_of(&mut self, actor: &str) -> Option<Tenant> {
        self.named(actor).map(|(tenant, _)| tenant)
    }

    /// Every tenant an observer can tell is there now, each by its place in `told`: each one an actor a client asked of,
    /// or a node holds, is under, written as the last such actor's name has it. One told for the first time so written is
    /// looked for in every finished ask read and every row kept.
    fn tenants(&mut self, seen: &dyn Sees) -> BTreeMap<Tenant, usize> {
        let mut actors: Vec<String> = seen.actors().to_vec();
        for node in seen.nodes() {
            actors.extend(seen.held(node));
        }
        let mut now = BTreeMap::new();
        for actor in &actors {
            let Some((tenant, written)) = self.named(actor) else {
                continue;
            };
            let place = match self.places.get(&(tenant, written.clone())) {
                Some(place) => *place,
                None => self.told(tenant, written, seen.asking()),
            };
            now.insert(tenant, place);
        }
        now
    }

    /// A tenant told for the first time, so written: looked for in each finished ask read so far, in the order heard,
    /// and in each ask still going (`going`), and in each row kept. An answer that names it counts only if no request
    /// to its actor sent no later than it did, its own included, finished or not.
    fn told(&mut self, tenant: Tenant, written: Written, going: &[Heard]) -> usize {
        let place = self.told.len();
        let read = self.heard.asks();
        for heard in read.iter().chain(going) {
            if written.in_bytes(&heard.body) {
                let sent = self.asked.entry(heard.actor.clone()).or_default().entry(place);
                let sent = sent.or_insert(heard.sent_at);
                *sent = (*sent).min(heard.sent_at);
            }
        }
        let mut first_answer = None;
        for (at, heard) in read.iter().enumerate() {
            if first_answer.is_none() && !given(&self.asked, heard, place) && answer_names(heard, (tenant, &written)) {
                first_answer = Some(at);
            }
        }
        for rows in self.logs.values_mut().flat_map(BTreeMap::values_mut) {
            for row in rows {
                if written.in_bytes(&row.row.1) {
                    row.names.insert(place);
                }
            }
        }
        self.places.insert((tenant, written.clone()), place);
        self.told.push(TenantSeen {
            tenant,
            written,
            first_answer,
        });
        place
    }

    /// Each finished ask no look has read yet, in the order heard, read for each tenant told so far: an answer that names
    /// one counts only if no request to its actor sent no later than it did, its own included. Each request is read for
    /// the tenants it names before any answer is judged, every ask still going among them (`Sees::asking`), so a write
    /// sent before a read and still in flight, or heard after it, lets the read's answer name what the write named.
    fn hear(&mut self, seen: &dyn Sees) {
        let heard = seen.heard();
        let from = self.heard.read(heard);
        for one in heard.iter().skip(from).chain(seen.asking()) {
            for (place, told) in self.told.iter().enumerate() {
                if told.written.in_bytes(&one.body) {
                    let sent = self.asked.entry(one.actor.clone()).or_default().entry(place);
                    let sent = sent.or_insert(one.sent_at);
                    *sent = (*sent).min(one.sent_at);
                }
            }
        }
        for (at, one) in heard.iter().enumerate().skip(from) {
            for (place, told) in self.told.iter_mut().enumerate() {
                if told.first_answer.is_none()
                    && !given(&self.asked, one, place)
                    && answer_names(one, (told.tenant, &told.written))
                {
                    told.first_answer = Some(at);
                }
            }
        }
    }

    /// This node's log of this actor as its rows read now. Where the walk of the rows kept for it goes on
    /// (`walk_goes_on`: the rows now overlap those kept, each byte for byte, or start just past them, at a checkpoint
    /// at their first, as a node serves its log once it took out the rows before its checkpoint, S-LOG-10), the rows
    /// kept up to the first one new stand, those before the rows' first among them, so a message or a copy's source a
    /// trim took out still counts; anything else starts again from the rows now. Each new row is decoded and read for
    /// the tenants it names; the first that does not decode is `Err`.
    fn read(&mut self, seen: &dyn Sees, (node, actor): (u64, &str), rows: &[temper_kernel::Row]) -> Result<(), String> {
        let own = self.tenant_of(actor);
        let mut kept = self
            .logs
            .get_mut(&node)
            .and_then(|of_node| of_node.remove(actor))
            .unwrap_or_default();
        let first = || rows.first().and_then(|(_, row)| CommitRecord::from_row(row).ok());
        let goes_on = walk_goes_on(
            (&kept, rows),
            (
                |kept: &RowRead| Some(kept.commit.position),
                |(key, _): &temper_kernel::Row| log_position(key),
            ),
            |kept, row| kept.row == *row,
            || checkpoints_of(seen, (node, actor), first().as_ref()),
        );
        let (stand, same) = goes_on.unwrap_or((0, 0));
        kept.truncate(stand);
        for row in rows.iter().skip(same) {
            let commit = decoded_row(node, actor, &row.1)?;
            let crossed_read = own.and_then(|own| {
                let mut read = commit.platform_positions.iter();
                read.position(|read| read.log != CLUSTER_LOG && self.tenant_of(&read.log) != Some(own))
            });
            let names = self
                .told
                .iter()
                .enumerate()
                .filter(|(_, told)| told.written.in_bytes(&row.1));
            let names = names.map(|(place, _)| place).collect();
            kept.push(RowRead {
                row: row.clone(),
                commit,
                crossed_read,
                names,
            });
        }
        self.logs.entry(node).or_default().insert(actor.to_owned(), kept);
        Ok(())
    }

    /// Each tenant told (by its place) that this commit of an app's index may name: of each copy it writes, what the
    /// rows kept of its source name, on any node, up to the source's position (`source_of`), a copy holding its record
    /// as its source's commits to that position left it; and of each of its own entries saying where an actor's files
    /// stood or that it has seen all of that actor (`stored_at_of`), what that actor's name names, a name the runtime gave it under this app's scope, as a
    /// request may have named it (a desk named by another tenant's whole runtime name, at the S-TENANT-07 reach).
    fn copied_into(&self, app: &str, commit: &CommitRecord) -> BTreeSet<usize> {
        // An index names an actor as the actor named itself in the rows it answered, within its app (`Runner-r0`, seen
        // at the S-TENANT-07 reach): the actor of this app by that name. A whole runtime name is taken as it is, and
        // counts only if it is of this app: one of another scope is no source of this index's.
        let of_this_app = |actor: String| match tenant_of(&actor) {
            None => Some(format!("{app}{actor}")),
            Some(_) => actor.starts_with(app).then_some(actor),
        };
        let mut names = BTreeSet::new();
        for (source, position) in commit.written.iter().filter_map(source_of) {
            let Some(source) = of_this_app(source) else { continue };
            let rows = self.logs.values().filter_map(|of_node| of_node.get(&source));
            let to_position = rows.flat_map(|rows| rows.iter().filter(|row| row.commit.position <= position));
            names.extend(to_position.flat_map(|row| row.names.iter().copied()));
        }
        for actor in commit.written.iter().filter_map(stored_at_of).filter_map(of_this_app) {
            let named = self
                .told
                .iter()
                .enumerate()
                .filter(|(_, told)| told.written.in_bytes(actor.as_bytes()));
            names.extend(named.map(|(place, _)| place));
        }
        names
    }

    /// This node's log of this actor as last read.
    fn log(&self, (node, actor): (u64, &str)) -> &[RowRead] {
        self.logs
            .get(&node)
            .and_then(|of_node| of_node.get(actor))
            .map_or(&[], Vec::as_slice)
    }
}

impl NoTenantCrossed {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// Each node's log of each actor a commit or a restore of this transition changed (`new`, decision 208), or at the
    /// run's end each it holds, as the node serves it now, a message's receiver included, which no client may have
    /// asked of, and each one an earlier look could not read: each row as the node holds it, and the commit it reads
    /// as, kept. A read that fails, whatever failed, is kept for a later look (`Unread::look`).
    fn served(&self, new: Option<&Seen<'_>>, seen: &dyn Sees, kept: &mut Carried) -> Result<Vec<ReadNow>, Broken> {
        let no_look = |_| None;
        let read = match new {
            Some(new) => self.unread.look_at(new, seen, no_look),
            None => self.unread.look(seen, no_look),
        };
        let mut logs = vec![];
        for (node, actor, rows) in read.map_err(|why| self.broken(why))? {
            kept.read(seen, (node, &actor), &rows).map_err(|why| self.broken(why))?;
            logs.push((node, actor));
        }
        Ok(logs)
    }

    /// No answer of an actor of one tenant names another, unless its request or an earlier one to that actor did: the
    /// first answer heard that names a tenant told now so (`TenantSeen::first_answer`), as it is written now, and the
    /// first such tenant it names.
    fn answers(&self, seen: &dyn Sees, kept: &Carried, tenants: &BTreeMap<Tenant, usize>) -> Result<(), Broken> {
        let first = tenants
            .values()
            .filter_map(|place| kept.told.get(*place).and_then(|told| told.first_answer))
            .min();
        let Some(heard) = first.and_then(|at| seen.heard().get(at)) else {
            return Ok(());
        };
        let other = tenants
            .iter()
            .find(|(_, place)| kept.told.get(**place).is_some_and(|told| told.first_answer == first));
        match (other, tenant_of(&heard.actor)) {
            (Some((other, _)), Some(own)) => Err(self.broken(format!(
                "{}'s answer names tenant {other:x}, which neither its request nor an earlier one to it did, and it is \
                 tenant {own:x}'s",
                heard.actor
            ))),
            _ => Ok(()),
        }
    }

    /// No commit of one tenant read another's platform log; and none that no message caused names another tenant that
    /// neither a request sent to its actor, nor its actor's own name, nor a message its log took named, nor, of an app's
    /// index, a copy's source (`Carried::copied_into`). A caller may
    /// give an id that holds another tenant's name, which the runtime then holds under the caller's own scope, so that
    /// text comes into an actor by a request, by its name or by a message, and a fire or an intent may carry it on from
    /// its actor's own state. A message's commit is judged by who sent it, in `messages`, not by the text it carries.
    fn commits(
        &self,
        seen: &dyn Sees,
        logs: &[ReadNow],
        kept: &mut Carried,
        tenants: &BTreeMap<Tenant, usize>,
    ) -> Result<(), Broken> {
        let going = seen.asking();
        let mut judged = vec![];
        for (node, actor) in logs {
            let Some(own) = kept.tenant_of(actor) else { continue };
            let app = index_of(actor);
            let log = kept.log((*node, actor));
            let asked = kept.asked.get(actor);
            let going: Vec<&Heard> = going.iter().filter(|heard| heard.actor == *actor).collect();
            let by_message = || {
                log.iter()
                    .filter(|row| row.commit.cause.of_move() == Some(Cause::Message))
            };
            for row in log {
                let at = row.commit.position;
                if let Some(read) = row.crossed_read.and_then(|at| row.commit.platform_positions.get(at)) {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: its commit at {at} read {} at {}, which is not tenant {own:x}'s",
                        read.log, read.position
                    )));
                }
                if row.commit.cause.of_move() == Some(Cause::Message) {
                    continue;
                }
                let copied = app
                    .as_deref()
                    .map(|app| kept.copied_into(app, &row.commit))
                    .unwrap_or_default();
                let other = tenants.iter().find(|&(&other, &place)| {
                    let Some(told) = kept.told.get(place) else {
                        return false;
                    };
                    other != own
                        && row.names.contains(&place)
                        && !told.written.in_bytes(actor.as_bytes())
                        && !asked.is_some_and(|asked| asked.contains_key(&place))
                        && !going.iter().any(|heard| told.written.in_bytes(&heard.body))
                        && !by_message().any(|taken| taken.names.contains(&place))
                        && !copied.contains(&place)
                });
                if let Some((other, _)) = other {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: its commit at {at} names tenant {other:x}, which no request sent to it, \
                         its name or a message it took named, and it is tenant {own:x}'s"
                    )));
                }
                judged.push((actor.clone(), at));
            }
        }
        kept.commits_judged.extend(judged);
        Ok(())
    }

    /// Every commit a message caused, in these logs (`logs`), was sent from its own tenant: its key is a follow-on key
    /// of a sender's commit, or the key of a give-up its claim facts hold (`claims::give_ups_in`), as that sender's log
    /// holds it, among the logs kept of actors a node has a place for (`senders`), and one such sender is in its tenant.
    fn messages(&self, (logs, senders_in): (&[ReadNow], &[ReadNow]), kept: &mut Carried) -> Result<(), Broken> {
        let sending: Vec<Option<Tenant>> = senders_in.iter().map(|(_, actor)| kept.tenant_of(actor)).collect();
        let owns: Vec<Option<Tenant>> = logs.iter().map(|(_, actor)| kept.tenant_of(actor)).collect();
        let mut senders: BTreeMap<&CommitKey, BTreeSet<Option<Tenant>>> = BTreeMap::new();
        for ((node, actor), own) in senders_in.iter().zip(&sending) {
            for row in kept.log((*node, actor)) {
                let given_up = give_ups_in(&row.commit).filter_map(|(_, fact)| match fact {
                    ClaimFact::GivesUp { key, .. } => Some(key),
                    _ => None,
                });
                for key in row.commit.follow_on_keys.iter().chain(given_up) {
                    senders.entry(key).or_default().insert(*own);
                }
            }
        }
        let mut judged = vec![];
        let mut unsent = vec![];
        for ((node, actor), own) in logs.iter().zip(&owns) {
            let Some(own) = *own else { continue };
            let mut a_sender_unseen = false;
            for row in kept.log((*node, actor)) {
                let commit = &row.commit;
                if commit.cause.of_move() != Some(Cause::Message) {
                    continue;
                }
                let Some(from) = senders.get(&commit.key) else {
                    // A sender whose log no node serves now, or an actor no client asked of, is not seen: nothing is
                    // judged of what it sent yet, and its receiver's log is judged again at every look (`unsent`).
                    a_sender_unseen = true;
                    continue;
                };
                if !from.contains(&Some(own)) {
                    return Err(self.broken(format!(
                        "{actor} on node {node}: its commit at {} took a message only senders outside tenant {own:x} \
                         sent: {from:x?}",
                        commit.position
                    )));
                }
                judged.push((actor.clone(), commit.position));
            }
            unsent.push(((*node, actor.clone()), a_sender_unseen));
        }
        kept.messages_judged.extend(judged);
        for (log, a_sender_unseen) in unsent {
            if a_sender_unseen {
                kept.unsent.insert(log);
            } else {
                kept.unsent.remove(&log);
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
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|why| self.broken(why))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(kept) = self.kept.try_borrow() else {
            return vec![];
        };
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        vec![
            ("answers held to the tenants told", count(kept.answers_judged)),
            ("commits held to their tenant", count(kept.commits_judged.len())),
            (
                "commits of a message held to their senders' tenant",
                count(kept.messages_judged.len()),
            ),
        ]
    }
}

impl NoTenantCrossed {
    /// One look. Every look reads, so a log kept unread is read again at it whatever this look can judge. It judges the
    /// logs it read now (`served`); but where the tenants told now differ from those it last judged every log under,
    /// and at the run's end, every log it kept of an actor a node has a place for now. A message's senders are read
    /// from every such log, and each such log with a message no sender's log held yet is judged again (`unsent`).
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut kept = self
            .kept
            .try_borrow_mut()
            .map_err(|_| self.broken("this check's state is already in use by another look".to_owned()))?;
        let read = self.served(new, seen, &mut kept)?;
        let tenants = kept.tenants(seen);
        kept.hear(seen);
        if tenants.len() < 2 {
            return Ok(());
        }
        self.answers(seen, &kept, &tenants)?;
        kept.answers_judged = kept.heard.asks().len();
        let mut held: Vec<ReadNow> = vec![];
        for node in seen.nodes() {
            let actors = seen
                .held(node)
                .into_iter()
                .filter(|actor| kept.logs.get(&node).is_some_and(|of_node| of_node.contains_key(actor)));
            held.extend(actors.map(|actor| (node, actor)));
        }
        let logs = if new.is_none() || kept.judged_under.as_ref() != Some(&tenants) {
            kept.judged_under = Some(tenants.clone());
            held.clone()
        } else {
            read
        };
        self.commits(seen, &logs, &mut kept, &tenants)?;
        let mut receivers = logs;
        let unsent = held
            .iter()
            .filter(|log| kept.unsent.contains(*log) && !receivers.contains(*log));
        let unsent: Vec<ReadNow> = unsent.cloned().collect();
        receivers.extend(unsent);
        self.messages((&receivers, &held), &mut kept)
    }
}
