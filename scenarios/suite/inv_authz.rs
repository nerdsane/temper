//! The authorizer holds: nothing commits that the app's authorizer, as production builds it, would refuse.
//!
//! After each transition, each write of each commit in each node's log of an actor that a commit or a restore of that
//! transition changed (decision 208: `Seen::shown`, `unread::Changed`), and at the run's end in every node's log of
//! every actor, as that node serves it, is asked again of the app's authorizer, made as a host makes a machine's
//! (`UnderPolicy::of_the_host` over `temper_policy::CedarAuthorizers`), about that write at the commit's position. It is
//! asked through production's own `UnderPolicy`, the one `PolicySide` a machine's writes pass through, which asks
//! production's request for a write, `PolicyRequest::for_write`, over:
//! - the move the machine builds from the request the client sent, by production's own `move_of`, found by the commit's
//!   caller key among what the client sent, with the principal the commit's row names;
//! - the record as the move found it: its fields as the log last wrote them, or, for a record the move made, as it wrote
//!   them;
//! - the grants of the app's control actor's log. A node decides under the grants it has adopted, which S-POLICY-04 lets
//!   lag that log, and a commit does not say which it had, so a write holds if the authorizer authorizes it under the grants of
//!   some prefix of the log as served, from none of it to the last before the first control commit made under a key the
//!   client first asked after it heard the write's receipt, and is broken if it authorizes it under none. That commit and
//!   every one after it came after the write was decided, so no grant change the client asked for once it knew of the
//!   write decides it, however late the look that judges it. With no receipt heard, as of a try the client gave up on, no
//!   ask is known to be later, and every state counts; a change made after the write under a key asked before that
//!   receipt (an ask that may have run, landing late), or by the kernel under no caller's key, can still count, since no
//!   observer can place it.
//!
//! What it can't judge, it counts rather than passes over: a write of a commit no request of the client's caused (a
//! timer's fire, a delivery, a message, a module's answer, the kernel's own), or whose request the client's record
//! doesn't hold. `authz_holds` says how many of each a look found, and the seed's report says how many in all (`judged`,
//! and `counted` beside it); nothing yet asks a floor of them at a run's end (`at_the_end` could), so a storm that
//! judges no write is not yet caught (inventory row "inv_authz write side's gaps" names it), only said. A walk that
//! stops at a log it can't read keeps none of what it counted on that walk, and the commits it judged are passed over
//! when the log is walked again, so the count can be low, never high. A log read that fails, whatever failed, is no
//! look at that log, and neither is a log on a disk a fault changed where it lay, nor a node's serving none of it: it
//! is kept, and read again at every later look until it reads, and what it holds is judged then, since what a log was
//! judged at keeps only the commits judged. One still unread at the run's end, after the quiet phase, breaks it
//! (`at_the_end`).
//!
//! It names no SPEC promise in `covers` yet. The same defect planted at the machine's own two asks, `policy_says_first`
//! and `ask_policy` (the kernel asking its authorizer of an App's or a stranger's move as a person's, as
//! run/logs/suite-refusal/the-authorizer-asked-as-a-person-at-the-machine.patch does), shows it failing on S-POLICY-01's
//! default deny for a request's writes, and on nothing else: not on a commit under an old bundle's authorizer after a deploy (it asks the authorizer of
//! the bundle the commit names), not on S-AUTH-04's other causes, and not on S-POLICY-04, since the storm's apps read
//! no grant and the any-prefix rule above passes a revoked grant. What it covers is named once each is shown.
//!
//! Known gaps: the record as the move found it is this file's fold of the log's written rows, where production's fold
//! also fills a declared field a row lacks with its initial value, so the two differ after a deploy that adds a field
//! (the storm makes none); and grants are taken by `grants_in` at the commit's time, where a node adopts its control
//! actor's answer and filters at its own clock, which differ only for a grant that expires.
//!
//! This asks the authorizer itself again, so it catches a machine, a host or a kernel path that writes what its authorizer would
//! refuse, and not an authorizer that answers wrongly: that is the policy scenarios' to catch. It asks through production's
//! `UnderPolicy`, as the machine does, so a wrong `UnderPolicy` is one more authorizer that answers wrongly, and inv_policy
//! (policy_holds), which judges from the fixture's policy text, catches it: run/logs/triage-t3/the-authorizer-asked-as-a-
//! person.patch, which turns a stranger into a person inside that `PolicySide` and at the machine's first ask, passes
//! here and breaks policy_holds. That holds while the fixtures' policies turn on no grant and no record's state: once
//! one does, a defect in how `UnderPolicy` carries the grants is caught by neither, since policy_holds' table holds no
//! grant yet.
//!
//! A move the client heard refused by the policy writes nothing, and this file judges none: inv_grants judges each
//! against the grants and their window (S-POLICY-04), and inv_policy (policy_holds) against the policy's text. inv_grants asks the authorizer through this file's `Asked` and `heard_committed`.
//!
//! A look reads each log a commit or a restore changed, as it read every log after every step before, and judges only
//! what is new: what it carries to the next is what later looks need. Each ask the client finished is read once, for
//! its key, its move and the position its answer is a receipt at, and when it was sent and its end heard: what the
//! client heard is only ever added to, each ask as it finished (`HeardLog`), so an ask read once reads the same at
//! every later look. Each node's log of an actor keeps the rows a walk of it came to, with each record as those rows
//! wrote it, so a later look that reads those same rows first, their commits at positions that rose, goes on from past
//! them: `authz_holds` puts each commit it passes in `judged_at` at its position, judged or counted as one it can't
//! judge, so each of theirs is the commit there that a walk from the first row would find and pass over, writing what
//! it wrote. Any other log, and one whose last walk broke, is walked from its first row, as before. Each control log
//! keeps the rows it decoded and what they hold, and is decoded again only when its rows are not the same.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::invariant::{Broken, Heard, Invariant, Observed, Seen, Sees, Snapshot, SpecId, decoded_row, plain_move};
use super::unread::Changed;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_kernel::commit::{CommitKey, CommitRecord, HiredFor, MoveReply, MoveRequest, asked_first, move_of};
use temper_kernel::control::{CONTROL_ACTOR, ControlReply, ControlRequest, grants_in};
use temper_kernel::grants::AdoptedGrants;
use temper_kernel::policy::{Authority, PolicyAnswer};
use temper_kernel::read::UnderPolicy;
use temper_kernel::scope::{ActorScope, AppScope, RunningScope, ScopeHandle, mint_running};
use temper_policy::CedarAuthorizers;
use temper_sim::Event;
use temper_step::authorized::{NotAuthorized, PolicySide, WriteAsked, authorize};
use temper_step::{ActorRecords, Move, StepOutcome, TransitionTable, step};

/// The SPEC IDs this invariant covers: none until a plant shows each (the doc above).
pub const fn covers() -> &'static [SpecId] {
    &[]
}

/// One actor's log as one node serves it, by the actor's runtime name.
#[derive(Clone, Copy, Debug)]
pub struct Served<'a> {
    pub node: u64,
    pub actor: &'a str,
    pub log: &'a [CommitRecord],
}

/// The app an actor's commits name, as the storm loaded it, and its control actor's log, as some node serves it, or
/// with `control_served` false, as none does now: then only its first state, no grants, is known.
#[derive(Clone, Copy, Debug)]
pub struct Its<'a> {
    pub app: &'a App,
    pub control_log: &'a [CommitRecord],
    pub control_served: bool,
}

/// Why a walk of a log stopped short of its end: a write broke, or a write wants the grants of a control log no node
/// serves now, so it waits, unread, for a look that reads that log (DST-FINDINGS 210).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    Broke(String),
    Unread(String),
}

/// How many writes a look judged, and how many it could not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuthzCounts {
    pub writes: u64,
    pub unjudged: u64,
}

/// Each record of an actor as its log's commits so far have written it: what a later move of it finds.
type Stood = BTreeMap<(Name, OpaqueId), BTreeMap<Name, Value>>;

/// Every write of these commits of this log holds at the authorizer, or the first that does not, said. `served.log` holds the
/// log's commits from some row on, and `stood` each record as the commits before that row wrote it, which this carries
/// on past them; a walk from the first row starts with nothing written. `app_of` gives the app a commit's bundle names,
/// with its control log; `sent` gives the request the client sent under this caller's key. A commit `judged_at` holds
/// at its position, the same row whole, was judged on this node before, so it is only read for what it wrote; a
/// position a node filled again with another commit is judged again. Each commit judged now is kept there.
pub fn authz_holds<'a>(
    served: Served<'_>,
    (app_of, sent): (
        impl Fn(&str) -> Option<Its<'a>>,
        impl Fn(&str, u64) -> Option<(MoveRequest, BTreeSet<String>)>,
    ),
    (judged_at, stood): (&mut BTreeMap<u64, CommitRecord>, &mut Stood),
) -> Result<AuthzCounts, Stopped> {
    let RunningScope::Actor(actor) =
        mint_running(served.actor).map_err(|why| Stopped::Broke(format!("{}: {why:?}", served.actor)))?
    else {
        // A tenant's platform log runs no app's authorizer.
        return Ok(AuthzCounts::default());
    };
    let serving_in = actor.app();
    // The authorizer of each bundle the log's commits ran under, made once.
    let mut authorizers: BTreeMap<String, ReplayPolicy> = BTreeMap::new();
    let mut judged = AuthzCounts::default();
    for commit in served.log {
        let mut judge = None;
        let seen_before = judged_at.get(&commit.position) == Some(commit);
        if !seen_before
            && let (Some(Cause::Request), CommitKey::Caller(key), Some(its)) =
                (commit.cause.of_move(), &commit.key, app_of(&commit.bundle))
            && let Some((request, asked_after)) =
                sent(key, commit.position).filter(|(request, _)| request.action == commit.action)
            && let Some(declared) = its.app.action(&request.set, &commit.action)
            && let Ok(mut one) = move_of(its.app, &request, declared, Cause::Request, &commit.commit_time)
        {
            // The authorizer is asked of what committed: its principal, as its row has it, beside the request's input.
            one.principal = commit.principal.clone();
            // No state at or after a control commit the client asked for after this write decided it.
            let latest = its
                .control_log
                .iter()
                .position(|control| matches!(&control.key, CommitKey::Caller(key) if asked_after.contains(key)))
                .unwrap_or(its.control_log.len());
            judge = Some((one, its, latest, request.only_roles.clone()));
        }
        for written in &commit.written {
            let place = (written.record.clone(), written.id.clone());
            let Some((one, its, latest, only_roles)) = &judge else {
                if !seen_before {
                    judged.unjudged = judged.unjudged.saturating_add(1);
                }
                stood.insert(place, written.fields.clone());
                continue;
            };
            let authorizer = authorizers
                .entry(commit.bundle.clone())
                .or_insert_with(|| ReplayPolicy::of(its.app, &serving_in));
            let found = stood.get(&place).unwrap_or(&written.fields);
            let asked = WriteAsked {
                one,
                record: &written.record,
                id: &written.id,
                fields: found,
                position: commit.position,
            };
            // The whole log first, which is what a node that has heard it all decides under.
            let mut prefixes = (0..=*latest).rev().map(|end| AdoptedGrants {
                position: u64::try_from(end).unwrap_or(u64::MAX),
                grants: grants_in(its.control_log.get(..end).unwrap_or_default()),
            });
            let holds = prefixes.any(|held| {
                let under = authorizer.under(held.authority_at(&commit.commit_time));
                // As the machine asks it: as the agent hired for only the roles its request claimed, if it is one.
                under.is_some_and(|under| {
                    let hired = HiredFor {
                        under,
                        only_roles: only_roles.as_deref(),
                    };
                    hired.authorize(&asked).is_ok()
                })
            });
            // A write no state it knows lets through, where no node serves the control log now, may be one a grant
            // let through: its grants aren't known, so it waits for a look that reads them.
            if !holds && !its.control_served {
                return Err(Stopped::Unread(format!(
                    "{} on node {} at position {}: {} by {:?} wrote {} {}, which the real authorizer authorizes under no \
                     grants, and no node serves its app's control log now, so the grants it may have been decided \
                     under aren't known",
                    served.actor,
                    served.node,
                    commit.position,
                    commit.action.as_str(),
                    commit.principal,
                    written.record.as_str(),
                    written.id.as_str(),
                )));
            }
            if !holds {
                return Err(Stopped::Broke(format!(
                    "{} on node {} at position {}: {} by {:?} wrote {} {}, and the real authorizer authorizes that write \
                     there under none of its control log's {} grant states it may have been decided under",
                    served.actor,
                    served.node,
                    commit.position,
                    commit.action.as_str(),
                    commit.principal,
                    written.record.as_str(),
                    written.id.as_str(),
                    latest.saturating_add(1),
                )));
            }
            judged.writes = judged.writes.saturating_add(1);
            stood.insert(place, written.fields.clone());
        }
        judged_at.insert(commit.position, commit.clone());
    }
    Ok(judged)
}

/// The suite's invariant (run/unit-notes/new-dst-design.md): after every step, every write of every commit on every node's
/// log as it serves it holds at the authorizer. What each node's log has been judged at is kept, so each commit is asked of the
/// authorizer once on each node that serves it.
#[derive(Debug, Default)]
pub struct AuthzHolds {
    judged: RefCell<BTreeMap<(u64, String), BTreeMap<u64, CommitRecord>>>,
    /// Each node's log of an actor that a look could not read, with why: read again at every later look until it reads,
    /// and at the run's end it must have.
    unread: RefCell<BTreeMap<(u64, String), String>>,
    /// Each ask the client has finished, in the order their ends were heard, read once.
    asks: RefCell<Vec<AskRead>>,
    /// How far a walk of each node's log of an actor came (`Walked`).
    walked: RefCell<BTreeMap<(u64, String), Walked>>,
    /// Each node's log of an app's control actor, as last decoded.
    controls: RefCell<BTreeMap<(u64, String), Decoded>>,
    /// How many writes the looks so far judged, and how many they could not, each counted on each node that serves it.
    counts: Cell<AuthzCounts>,
    /// Which logs a look reads (decision 208): while the run goes on, each a commit or a restore of the transition
    /// changed, and at the run's end each every node has a place for.
    changed: Changed,
}

impl Invariant for AuthzHolds {
    fn name(&self) -> &'static str {
        "authz_holds"
    }
    fn covers(&self) -> &'static [SpecId] {
        covers()
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now).map_err(|what| self.broken(what))
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen).map_err(|what| self.broken(what))?;
        let unread = self
            .unread
            .try_borrow_mut()
            .map_err(|_| self.broken("this check's state is already in use by another look".to_owned()))?;
        match unread.iter().next() {
            Some(((node, actor), why)) => Err(self.broken(format!(
                "{actor} on node {node}: its log never read again before the run's end, so the writes it holds were \
                 never asked of the authorizer: {why} ({} log(s) unread in all)",
                unread.len()
            ))),
            None => Ok(()),
        }
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("writes asked of the authorizer", self.counts.get().writes)]
    }
    fn counted(&self) -> Option<String> {
        Some(format!(
            "{} writes not judged, since no request of the client's caused them or its record doesn't hold that request",
            self.counts.get().unjudged
        ))
    }
}

impl AuthzHolds {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: each log a commit or a restore of this transition changed (`new`, decision 208), or at the run's end
    /// each log each node holds, and each one a look could not read before, read now and judged where it reads.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), String> {
        let in_use = || "this check's state is already in use by another look".to_owned();
        // Each ask the client made, read once: those it finished, past those read before, and those it is making now.
        let mut asks = self.asks.try_borrow_mut().map_err(|_| in_use())?;
        let heard = seen.heard();
        let from = asks.len();
        asks.extend(heard.get(from..).unwrap_or_default().iter().map(AskRead::of));
        let mut judged = self.judged.try_borrow_mut().map_err(|_| in_use())?;
        let mut unread = self.unread.try_borrow_mut().map_err(|_| in_use())?;
        let mut walked = self.walked.try_borrow_mut().map_err(|_| in_use())?;
        let mut decoded = self.controls.try_borrow_mut().map_err(|_| in_use())?;
        let mut to_read: BTreeSet<(u64, String)> = unread.keys().cloned().collect();
        to_read.extend(self.changed.to_read(new, seen)?);
        // A look with no log to read judges nothing, so it reads nothing more: what follows is for the logs it reads.
        if to_read.is_empty() {
            return Ok(());
        }
        let going: Vec<AskRead> = seen.asking().iter().map(AskRead::of).collect();
        let every_ask = || asks.iter().chain(&going);
        // Each node, and each actor it has a place for, read once for the look, for where each app's control actor is.
        let held: Vec<(u64, Vec<String>)> = seen.nodes().into_iter().map(|node| (node, seen.held(node))).collect();
        let controls = controls_held(&held);
        for (node, actor) in to_read {
            let Ok(RunningScope::Actor(handle)) = mint_running(&actor) else {
                unread.remove(&(node, actor));
                continue;
            };
            // A read that fails, whatever failed, is no look at that log: it waits for a look that reads it.
            let (control_log, control_served) = match control_log_of(seen, &handle, &controls, &mut decoded) {
                Ok(Some(log)) => (log, true),
                Ok(None) => (Arc::default(), false),
                Err(why) => {
                    unread.insert((node, actor), why);
                    continue;
                }
            };
            let rows = match seen.served_rows(node, &actor) {
                Ok(Some(rows)) => rows,
                // A node serving no log of it now has shown none of what it held: an unread log stays unread, unless that
                // node's copy is gone for good (unread.rs), and one a commit or a restore
                // changed is read again at a later look while its node has a place for its actor.
                Ok(None) => {
                    if seen.let_go_for_good(node, &actor) {
                        unread.remove(&(node, actor.clone()));
                    }
                    if new.is_some() {
                        self.changed.read(seen, (node, &actor), false)?;
                    }
                    continue;
                }
                Err(why) => {
                    unread.insert((node, actor), why);
                    continue;
                }
            };
            let walk = walked.entry((node, actor.clone())).or_default();
            // The rows past those an earlier walk came to, if it can go on from there, decoded; else every row.
            let on_from = walk.goes_on_at(&rows);
            let mut log = Vec::with_capacity(rows.len().saturating_sub(on_from));
            let mut failed = None;
            for (_, row) in rows.get(on_from..).unwrap_or_default() {
                match decoded_row(node, &actor, row) {
                    Ok(commit) => log.push(commit),
                    Err(why) => {
                        failed = Some(why);
                        break;
                    }
                }
            }
            if let Some(why) = failed {
                unread.insert((node, actor), why);
                continue;
            }
            unread.remove(&(node, actor.clone()));
            self.changed.read(seen, (node, &actor), true)?;
            let served = Served {
                node,
                actor: &actor,
                log: &log,
            };
            let app_of = |bundle: &str| {
                seen.app_of(bundle).map(|app| Its {
                    app,
                    control_log: &control_log,
                    control_served,
                })
            };
            // The move as the client first asked it under this key, and each key it first asked after it heard this
            // commit's receipt: the write was decided before that. With no receipt heard, no ask is known to be later.
            // Many asks go on at once, so first is first sent, the receipt is the first heard of those told it, and
            // after it is sent after its end was heard: an ask sent while it went on is not known to be later.
            let sent_as = |key: &str, position: u64| {
                let under_it = every_ask().filter(|ask| ask.request.as_ref().is_some_and(|request| request.key == key));
                let request = under_it.min_by_key(|ask| ask.sent_at)?.request.as_ref()?;
                let receipt = every_ask()
                    .filter(|ask| ask.receipt == Some(position) && ask.key.as_deref() == Some(key))
                    .filter_map(|ask| ask.ended_at)
                    .min();
                let asked_after = receipt.map_or_else(BTreeSet::new, |ended| {
                    let asked_before: BTreeSet<&String> = every_ask()
                        .filter(|ask| ask.sent_at < ended)
                        .filter_map(|ask| ask.key.as_ref())
                        .collect();
                    let after = every_ask()
                        .filter(|ask| ask.sent_at > ended)
                        .filter_map(|ask| ask.key.as_ref());
                    after.filter(|key| !asked_before.contains(key)).cloned().collect()
                });
                Some((request.clone(), asked_after))
            };
            let at = judged.entry((node, actor.clone())).or_default();
            let mut stood = if on_from == 0 {
                Stood::new()
            } else {
                std::mem::take(&mut walk.stood)
            };
            match authz_holds(served, (app_of, sent_as), (at, &mut stood)) {
                Ok(found) => {
                    let so_far = self.counts.get();
                    self.counts.set(AuthzCounts {
                        writes: so_far.writes.saturating_add(found.writes),
                        unjudged: so_far.unjudged.saturating_add(found.unjudged),
                    });
                }
                // A walk that stopped came to no end: the next walks this log from its first row.
                Err(Stopped::Broke(why)) => {
                    *walk = Walked::default();
                    return Err(why);
                }
                Err(Stopped::Unread(why)) => {
                    *walk = Walked::default();
                    unread.insert((node, actor), why);
                    continue;
                }
            }
            walk.came_to(&rows, on_from, &log, stood);
        }
        Ok(())
    }
}

/// How far a walk of one node's log of an actor came: the rows it walked, from the first, each record as they wrote it,
/// whether their commits' positions rose all the way, and the last of them. A walk of a log that begins with these same
/// rows goes on from past them only if they rose: then each of their commits is the one `judged_at` holds at its
/// position, which a walk from the first row would pass over, writing what they wrote.
#[derive(Debug, Default)]
struct Walked {
    rows: Vec<(Vec<u8>, Vec<u8>)>,
    stood: Stood,
    rose: bool,
    last: Option<u64>,
}

impl Walked {
    /// The row a walk of these rows goes on from: past every row this walked, if these begin with them and their
    /// positions rose; else the first.
    fn goes_on_at(&self, rows: &[temper_kernel::Row]) -> usize {
        let came = self.rows.len();
        let same = rows.get(..came).is_some_and(|first| *first == self.rows[..]);
        if came > 0 && self.rose && same { came } else { 0 }
    }

    /// A walk of these rows, from `from` on, holding these commits, has come to their end and left `stood`.
    fn came_to(&mut self, rows: &[temper_kernel::Row], from: usize, log: &[CommitRecord], stood: Stood) {
        let (mut rose, mut last) = if from == 0 {
            (true, None)
        } else {
            (self.rose, self.last)
        };
        for commit in log {
            if last.is_some_and(|before| commit.position <= before) {
                rose = false;
            }
            last = Some(commit.position);
        }
        if self.rows[..] != *rows {
            self.rows = rows.to_vec();
        }
        self.stood = stood;
        self.rose = rose;
        self.last = last;
    }
}

/// One node's log of an app's control actor as a look last decoded it: its rows, and the commits they hold.
#[derive(Debug, Default)]
struct Decoded {
    rows: Vec<(Vec<u8>, Vec<u8>)>,
    commits: Arc<Vec<CommitRecord>>,
}

impl Decoded {
    /// The commits these rows of this node's log of this control actor hold, decoded again only if they are not the rows
    /// last decoded; what `served_log` says of the first that does not decode.
    fn of(&mut self, node: u64, actor: &str, rows: &[temper_kernel::Row]) -> Result<Arc<Vec<CommitRecord>>, String> {
        if *rows != self.rows[..] {
            let mut commits = Vec::with_capacity(rows.len());
            for (_, row) in rows {
                commits.push(decoded_row(node, actor, row)?);
            }
            self.commits = Arc::new(commits);
            self.rows = rows.to_vec();
        }
        Ok(Arc::clone(&self.commits))
    }
}

/// One ask the client made, read once: the key it was sent under, if it is a move or a control request that commits
/// under one; the move it asks, in a form whose decision is the move's own (`Heard::the_move`); and the position its
/// answer was a receipt at, applied there or a repeat of it, if it was one.
#[derive(Debug)]
struct AskRead {
    key: Option<String>,
    request: Option<MoveRequest>,
    receipt: Option<u64>,
    /// When it was sent, and its end heard (`Heard::sent_at`, `Heard::ended_at`).
    sent_at: usize,
    ended_at: Option<usize>,
}

impl AskRead {
    fn of(heard: &Heard) -> Self {
        Self {
            key: key_of(&heard.body),
            request: heard.the_move(),
            receipt: receipt_at(heard),
            sent_at: heard.sent_at,
            ended_at: heard.ended_at,
        }
    }
}

/// The position of the commit whose receipt this ask's client heard, applied there or a repeat of it, if it heard one.
fn receipt_at(heard: &Heard) -> Option<u64> {
    let Some(Event::Answered { reply, .. }) = &heard.ended else {
        return None;
    };
    match MoveReply::from_bytes(reply) {
        Ok(MoveReply::Applied { position } | MoveReply::Replayed { position }) => Some(position),
        _ => None,
    }
}

/// The key a client's ask was sent under, if it is a move or a control request that commits under one.
fn key_of(body: &[u8]) -> Option<String> {
    if let Some(request) = plain_move(body) {
        return Some(request.key);
    }
    match ControlRequest::from_bytes(body).ok()? {
        ControlRequest::Propose { key, .. }
        | ControlRequest::Deploy { key, .. }
        | ControlRequest::RecordMaker { key, .. }
        | ControlRequest::Change { key, .. }
        | ControlRequest::Give { key, .. }
        | ControlRequest::Take { key, .. } => Some(key),
        ControlRequest::EndAdmission { .. }
        | ControlRequest::AdmissionOf { .. }
        | ControlRequest::AnswerOf { .. }
        | ControlRequest::Pointer
        | ControlRequest::Adopted
        | ControlRequest::Grants
        | ControlRequest::MayRead { .. }
        | ControlRequest::MayPropose { .. }
        | ControlRequest::ProposalOf { .. }
        | ControlRequest::ProposedUnder { .. }
        | ControlRequest::AskDecision { .. } => None,
    }
}

/// An app's authorizer, as a host makes a machine's: production's own `UnderPolicy`, made once and asked under one state of
/// grants after another, as a machine is once its node adopts each.
#[derive(Debug)]
struct ReplayPolicy(Option<UnderPolicy>);

impl ReplayPolicy {
    fn of(app: &App, serving_in: &ScopeHandle<AppScope>) -> Self {
        Self(Some(UnderPolicy::of_the_host(&CedarAuthorizers, app, serving_in)))
    }

    /// The authorizer, deciding under these grants.
    fn under(&mut self, authority: Authority) -> Option<&UnderPolicy> {
        let under = self.0.take()?.under(authority);
        Some(self.0.insert(under))
    }
}

/// Each app's control actor each node has a place for, by the app's key prefix: each node in turn, and each such actor in
/// the order the node gives them.
fn controls_held(held: &[(u64, Vec<String>)]) -> BTreeMap<String, Vec<(u64, String)>> {
    let mut controls: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
    for (node, actors) in held {
        for name in actors {
            if let Ok(RunningScope::Actor(control)) = mint_running(name)
                && control.scope().actor().as_str() == CONTROL_ACTOR
            {
                let at = controls.entry(control.app().app_key_prefix()).or_default();
                at.push((*node, name.clone()));
            }
        }
    }
    controls
}

/// The longest log of this actor's app's control actor that any node serves: a node decides under grants it heard from
/// that log, as far as it had come. `Err` if one of them doesn't read now, or sits on a disk a fault damaged, so the
/// longest isn't known; `None` if no node serves it now (DST-FINDINGS 210). Each is read now, in the order `controls`
/// holds them, and decoded only if its rows changed.
fn control_log_of(
    seen: &dyn Sees,
    actor: &ScopeHandle<ActorScope>,
    controls: &BTreeMap<String, Vec<(u64, String)>>,
    decoded: &mut BTreeMap<(u64, String), Decoded>,
) -> Result<Option<Arc<Vec<CommitRecord>>>, String> {
    let app = actor.app().app_key_prefix();
    let mut longest: Option<Arc<Vec<CommitRecord>>> = None;
    for (node, control) in controls.get(&app).map(Vec::as_slice).unwrap_or_default() {
        if let Some(rows) = seen.served_rows(*node, control)? {
            let log = decoded
                .entry((*node, control.clone()))
                .or_default()
                .of(*node, control, &rows)?;
            if longest.as_ref().is_none_or(|longest| log.len() > longest.len()) {
                longest = Some(log);
            }
        }
    }
    Ok(longest)
}

/// The length of the shortest prefix of the control log that holds every change of it the client heard committed
/// before an ask was sent at the moment `sent_at` (`Heard::sent_at`), each as a look saw it end (`ended_by`).
pub(super) fn heard_committed(heard: &[Heard], control: &str, sent_at: usize, ended_by: &BTreeMap<u64, u64>) -> usize {
    // Each ask whose end was heard before this one was sent, and the time of the look that first saw it end.
    let before = heard
        .iter()
        .filter(|one| one.ended_at.is_some_and(|ended| ended < sent_at));
    let committed = before.filter(|one| ended_by.contains_key(&one.id)).filter_map(|one| {
        let Some(Event::Answered { reply, .. }) = &one.ended else {
            return None;
        };
        let ControlReply::Committed { position } = ControlReply::from_bytes(reply).ok()? else {
            return None;
        };
        (one.actor == control).then_some(position)
    });
    committed.max().map_or(0, |position| {
        usize::try_from(position).unwrap_or(usize::MAX).saturating_add(1)
    })
}

/// A decided move, as its machine asks the authorizer of it: its app's table, the app and scope a host makes its authorizer of, the
/// move production builds of its request, and the records its actor's log held at the position it was decided on.
/// It asks through production's `HiredFor`, as `authz_holds` does, so neither sees a defect inside `HiredFor`. No
/// scenario catches one yet either: for a record that stands, the write's ask reads the fields its first ask read, so
/// with one write per move the two agree (focus-temper-v2's review, a Forum post, item 1).
pub(super) struct Asked<'a> {
    table: TransitionTable,
    app: &'a App,
    serving_in: ScopeHandle<AppScope>,
    declared: &'a Action,
    pub(super) one: Move,
    records: ActorRecords,
    stands: Option<BTreeMap<Name, Value>>,
    /// The position its commit would have filled.
    position: u64,
    /// The roles its caller's credential capped it to, if any (S-AUTH-08), which the machine asks the authorizer under.
    only_roles: Option<Vec<Name>>,
}

impl<'a> Asked<'a> {
    /// What the machine asks the authorizer of this move, decided on this last position of its actor's log, or `None` where
    /// that log holds a record other than its own, whose guard read the authorizer is asked of too, or production makes no
    /// move of its request.
    pub(super) fn of(
        app: &'a App,
        actor: &ScopeHandle<ActorScope>,
        (request, decided_on): (&MoveRequest, Option<u64>),
        log: &[CommitRecord],
        now_ms: u64,
    ) -> Option<Self> {
        let declared = app.action(&request.set, &request.action)?;
        let now = Time(Int::from_i128(i128::from(now_ms)));
        let one = move_of(app, request, declared, Cause::Request, &now).ok()?;
        let mut stood: BTreeMap<(Name, OpaqueId), BTreeMap<Name, Value>> = BTreeMap::new();
        for commit in log {
            for written in &commit.written {
                stood.insert((written.record.clone(), written.id.clone()), written.fields.clone());
            }
        }
        let own = (declared.record.clone(), request.record.clone());
        if stood.keys().any(|place| *place != own) {
            return None;
        }
        let stands = stood.get(&own).cloned();
        let records = stood
            .into_iter()
            .fold(ActorRecords::new(), |records, ((record, id), fields)| {
                records.with_stored(&record, &id, fields)
            });
        Some(Self {
            table: TransitionTable::new(app.clone()),
            app,
            serving_in: actor.app(),
            declared,
            one,
            records,
            stands,
            position: decided_on.map_or(0, |last| last.saturating_add(1)),
            only_roles: request.only_roles.clone(),
        })
    }

    /// Whether the machine, deciding this move under these grants, would refuse it by the policy: before its step, or
    /// where that lets it through and its step applies, at one of its writes. Both go through production's own
    /// `UnderPolicy`, made as a host makes a machine's, under these grants, asked as the roles its caller's credential
    /// capped it to, if any, as the machine asks (`HiredFor`, S-AUTH-08).
    pub(super) fn refused_under(&self, authority: Authority) -> bool {
        let under = UnderPolicy::of_the_host(&CedarAuthorizers, self.app, &self.serving_in).under(authority);
        let only_roles = self.only_roles.as_deref();
        let hired = HiredFor {
            under: &under,
            only_roles,
        };
        let said = asked_first(
            &self.table,
            (under.authorizer(), under.authority()),
            (self.declared, &self.one, &self.records, self.stands.as_ref()),
            |authorizer, asked| authorizer.decide(&asked.clone().capped(only_roles)),
            |said| *said == PolicyAnswer::Permit,
        );
        match said {
            PolicyAnswer::Refuse => true,
            PolicyAnswer::EngineError { .. } => false,
            PolicyAnswer::Permit => match step(&self.table, &self.records, &self.one) {
                StepOutcome::Refused(_) => false,
                StepOutcome::Applied(moved) => matches!(
                    authorize(moved, &self.records, &self.one, self.position, &hired),
                    Err(NotAuthorized::Refused)
                ),
            },
        }
    }
}
