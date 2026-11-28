//! What a module call and a calling module's run keep, as an observer reads them (S-MODULE-11, S-COMMIT-05, S-WORK-09):
//! each door call a run makes is journaled once before it is sent and ends at most once, a replay of the run never starts
//! a call its log has already ended, each module call comes to at most one outcome, and the outside world hears each
//! call's request at most once, and only one a log journaled as started. These name no SPEC promise in `covers` until a
//! plant another hand writes shows each failing within the checks' seeds (run/unit-notes/suite-coverage.md), but for
//! `each_call_ends_once`, which names the two its plants show failing on outside_work_holds_through_a_storm's seeds 15,
//! 35 and 39: S-WORK-09, for its clause that an outcome is journaled with its cause, since an end needs its ask
//! (plants/S-WORK-09/an-end-journaled-under-a-key-never-asked.patch), and S-LOG-10, since a checkpoint that loses that a
//! call ended makes it end twice across the checkpoint (plants/S-LOG-10/a-checkpoint-holds-an-ended-call-open.patch).
//! It does not judge S-WORK-09's clause that every follow-on ends: `every_call_has_an_outcome` asks that in the quiet
//! phase. Changed for t-v2-actor-db-cap.
//!
//! Each node's log of each actor it holds is read, as that node serves it (`Sees::held`), so a run's record that no
//! client asked of is judged too: while the run goes on, after each transition that a commit or a restore changed it in
//! (decision 208: `Seen::shown`, `Unread::look_at`), and at the run's end every log. The destinations a calling module
//! declares are kept from each log read, so each look holds the outside world's requests to every one seen so far. A
//! log a look can't read is deferred, never skipped (scenarios/suite/unread.rs): it is kept and read again at every
//! later look, and at the run's end every log still kept must read. Whether a request the outside world heard has a
//! journaled start is judged at a look that leaves no log kept, as it needs every log; the starts seen so far are kept
//! between looks, since a journaled start stays in its log. A row that does not decode breaks the run. A resend under
//! the same key is not built for a module's door call (docs/NOT-WIRED.md), so a call is heard at most once; once it is,
//! this counts the starts journaled per key instead.
//!
//! A record actor's log starts at its checkpoint P past 0 once that checkpoint takes the commits before P out (S-LOG-10,
//! inv_no_gap's `view_starts_at`). Then the journal judges read it after the commits below P that the run's earlier
//! looks of that node's log saw (`History`), so the same rules hold over the log's history: an end needs its ask, and a
//! door call's end its start, at a lower position in the kept log or in that history, and a call ended in that history
//! that ends again in the kept log ends twice. Any other log is judged as it stands. A commit no look read before a
//! checkpoint took it out leaves its ask unseen, and an end of it then breaks, the safe way: a handler holding the
//! actor's database open between commits can take a commit out before any look reads it (3ba602afed's case, where the
//! seeds' watcher judges such commits from the rows their node committed). Changed for t-v2-actor-db-cap: a record
//! actor's checkpoint takes out the commit that asked a call still waiting, and 62-storm-reach broke on its end.
//!
//! Each says how much it judged, for the seed's report (`judged`): the door calls whose journal it read, by actor, run
//! and place; the module calls whose outcome it read, by actor and call; and the door calls the outside world heard at
//! a calling module's destination, by key, at the last look.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::inv_no_gap::view_starts_at;
use super::invariant::{Broken, Invariant, LogUnread, Observed, Seen, Sees, Snapshot, SpecId};
use super::unread::Unread;
use temper_egress::effects::KEY_HEADER;
use temper_ir::kinds::door::{Door, Reach};
use temper_ir::kinds::module::ModuleForm;
use temper_ir::values::Name;
use temper_kernel::commit::CommitRecord;
use temper_kernel::module_call::{DoorEntry, door_call_key};

/// Each door call a run makes is journaled as started at most once and ended at most once, its end after its start, and
/// no start comes after its end: a run replayed from its journal is handed what the journal holds, and never sends again.
#[derive(Debug, Default)]
pub struct DoorCallsJournaledOnce {
    unread: Unread,
    /// Each door call whose journal a look read, by its actor, its run's key and its place.
    calls: RefCell<BTreeSet<(String, String, u32)>>,
    /// What the looks saw of each log below where it now starts. Added for t-v2-actor-db-cap (S-LOG-10).
    history: History,
}

/// Each module call comes to at most one outcome in its log: a run that ends twice, on two holders, journals the first.
#[derive(Debug, Default)]
pub struct EachCallEndsOnce {
    unread: Unread,
    /// Each module call whose outcome a look read, by its actor and its key.
    ends: RefCell<BTreeSet<(String, String)>>,
    /// What the looks saw of each log below where it now starts. Added for t-v2-actor-db-cap (S-LOG-10).
    history: History,
}

/// The outside world hears each door call of a calling module's run at most once, by the key it goes out under
/// (`temper_kernel::module_call::door_call_key`), and only a call some log journaled as started: a destination that does
/// not honour keys would see a second request as a second effect. It reads only requests to a destination a calling
/// module of a held actor's app declares, as that app's bundle names its host.
#[derive(Debug, Default)]
pub struct SendsOnceAJournaledStart {
    unread: Unread,
    /// Each door call's key a look has seen journaled as started.
    started: RefCell<BTreeSet<String>>,
    /// How many door calls' keys the outside world had heard at a calling module's destination, at the last look.
    heard: Cell<u64>,
    /// The hosts of the destinations a calling module of each actor a look read declares, kept from look to look.
    hosts: RefCell<BTreeSet<String>>,
    /// What the looks have counted of what the outside world heard ([`Counted`]).
    counted: RefCell<Counted>,
}

/// How many times the outside world heard each door call's key at one of `hosts`, counted over its first `upto`
/// requests, with `hosts` as many as `of_hosts`, and whether every log had been read at the look that counted them,
/// which then passed: what the outside world heard only grows, and so do `hosts` and `started`, so a look counts only
/// the requests past `upto`, unless `hosts` grew, when it counts them all again.
#[derive(Debug, Default)]
struct Counted {
    upto: usize,
    of_hosts: usize,
    times: BTreeMap<String, usize>,
    all_read: bool,
}

impl Invariant for DoorCallsJournaledOnce {
    fn name(&self) -> &'static str {
        "door_calls_journaled_once"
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
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(calls) = self.calls.try_borrow() else {
            return vec![];
        };
        vec![("door calls journaled", len_of(calls.len()))]
    }
}

impl DoorCallsJournaledOnce {
    /// One look: each log a commit or a restore of this transition changed (`new`), or at the run's end each log every
    /// node serves, and each kept from an earlier look, judged.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut calls = self.calls.try_borrow_mut().map_err(|_| broken(self.name(), in_use()))?;
        for Log { node, actor, commits } in served(new, seen, &self.unread).map_err(|what| broken(self.name(), what))? {
            // Changed for t-v2-actor-db-cap: a log that starts at its checkpoint is read after what the looks saw below it.
            let Some(below) = self
                .history
                .below(seen, &self.unread, (node, &actor), &commits)
                .map_err(|what| broken(self.name(), what))?
            else {
                continue;
            };
            door_calls_once(earlier(&below).chain(commits.iter()), |key, place| {
                calls.insert((actor.clone(), key.to_owned(), place));
            })
            .map_err(|what| broken(self.name(), format!("{actor} on node {node}: {what}")))?;
        }
        Ok(())
    }
}

impl Invariant for EachCallEndsOnce {
    fn name(&self) -> &'static str {
        "each_call_ends_once"
    }
    /// S-WORK-09's outcome journaled with its cause, and S-LOG-10's checkpoint that keeps a call's end, each with its
    /// plant (above). Changed for t-v2-actor-db-cap: it named none before its judge read a log's history below its
    /// checkpoint.
    fn covers(&self) -> &'static [SpecId] {
        &["S-WORK-09", "S-LOG-10"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(ends) = self.ends.try_borrow() else {
            return vec![];
        };
        vec![("module call outcomes", len_of(ends.len()))]
    }
}

impl EachCallEndsOnce {
    /// One look: each log a commit or a restore of this transition changed (`new`), or at the run's end each log every
    /// node serves, and each kept from an earlier look, judged.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut ends = self.ends.try_borrow_mut().map_err(|_| broken(self.name(), in_use()))?;
        for Log { node, actor, commits } in served(new, seen, &self.unread).map_err(|what| broken(self.name(), what))? {
            // Changed for t-v2-actor-db-cap: a log that starts at its checkpoint is read after what the looks saw below it.
            let Some(below) = self
                .history
                .below(seen, &self.unread, (node, &actor), &commits)
                .map_err(|what| broken(self.name(), what))?
            else {
                continue;
            };
            calls_end_once(earlier(&below).chain(commits.iter()), |key| {
                ends.insert((actor.clone(), key.to_owned()));
            })
            .map_err(|what| broken(self.name(), format!("{actor} on node {node}: {what}")))?;
        }
        Ok(())
    }
}

impl Invariant for SendsOnceAJournaledStart {
    fn name(&self) -> &'static str {
        "sends_once_a_journaled_start"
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
        served(None, seen, &self.unread).map_err(|what| broken(self.name(), what))?;
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("door calls the outside world heard", self.heard.get())]
    }
}

impl SendsOnceAJournaledStart {
    /// One look: the starts journaled in each log a commit or a restore of this transition changed, and in each kept
    /// from an earlier look, and the hosts of the destinations its actor's calling modules declare, kept; then every
    /// request the outside world heard at one of those hosts, held to them.
    fn look(&self, new: Option<&Seen<'_>>, seen: &Observed<'_>) -> Result<(), Broken> {
        let logs = served(new, seen, &self.unread).map_err(|what| broken(self.name(), what))?;
        let mut started = self
            .started
            .try_borrow_mut()
            .map_err(|_| broken(self.name(), in_use()))?;
        let mut hosts = self.hosts.try_borrow_mut().map_err(|_| broken(self.name(), in_use()))?;
        for Log { actor, commits, .. } in &logs {
            hosts.extend(calling_hosts(seen, actor));
            for commit in commits.iter() {
                for entry in &commit.door_journal {
                    if let DoorEntry::Started { key, place, .. } = entry {
                        let sent = door_call_key(key, *place)
                            .map_err(|why| broken(self.name(), format!("{actor}: run {key} names no key: {why:?}")))?;
                        started.insert(sent);
                    }
                }
            }
        }
        // Whether every log has been read: a start a kept log holds may be what a request heard came from.
        let all_read = self.unread.none_left().is_ok();
        let mut counted = self
            .counted
            .try_borrow_mut()
            .map_err(|_| broken(self.name(), in_use()))?;
        let all = seen.outside_heard();
        // Every key could break now when the counts start again or the last look had a log left unread; else only a key
        // heard again since, as each other passed the last look and nothing it was held to has changed for it since.
        let again = counted.of_hosts != hosts.len();
        if again {
            *counted = Counted::default();
        }
        let mut to_judge = BTreeSet::new();
        for request in all.get(counted.upto..).unwrap_or_default() {
            let to_a_calling_module = request.tls_name.as_ref().is_some_and(|host| hosts.contains(host));
            if !to_a_calling_module {
                continue;
            }
            for key in request.header(KEY_HEADER) {
                *counted.times.entry(key.to_owned()).or_default() += 1;
                to_judge.insert(key.to_owned());
            }
        }
        counted.upto = all.len();
        counted.of_hosts = hosts.len();
        let judge_all = again || !counted.all_read;
        counted.all_read = false;
        self.heard.set(len_of(counted.times.len()));
        let heard = counted
            .times
            .iter()
            .filter(|(key, _)| judge_all || to_judge.contains(*key));
        for (key, times) in heard {
            if *times > 1 {
                return Err(broken(
                    self.name(),
                    format!("the outside world heard door call {key} {times} times"),
                ));
            }
            if all_read && !started.contains(key) {
                return Err(broken(
                    self.name(),
                    format!("the outside world heard door call {key}, which no log journals as started"),
                ));
            }
        }
        counted.all_read = all_read;
        Ok(())
    }
}

/// The hosts of the destinations a calling module of this actor's app declares, as its bundle names them.
fn calling_hosts(seen: &dyn Sees, actor: &str) -> Vec<String> {
    let Some(app) = seen.app_served(actor) else {
        return vec![];
    };
    let named: BTreeSet<&str> = app
        .module_contracts
        .iter()
        .filter_map(|contract| match &contract.form {
            ModuleForm::Calling { destinations } => Some(destinations.iter().map(Name::as_str)),
            ModuleForm::Pure | ModuleForm::Signing => None,
        })
        .flatten()
        .collect();
    app.doors
        .iter()
        .filter_map(|door| match door {
            Door::Destination(destination) if named.contains(destination.name.as_str()) => match &destination.reach {
                Reach::Endpoint(endpoint) => Some(endpoint.host.as_str().to_owned()),
                Reach::ConnectionService { .. } => None,
            },
            _ => None,
        })
        .collect()
}

/// What broke, as this invariant names it.
const fn broken(invariant: &'static str, what: String) -> Broken {
    Broken { invariant, what }
}

/// What a borrow of a check's state says when another look already holds it.
fn in_use() -> String {
    "this check's state is already in use by another look".to_owned()
}

/// How many, as the report counts.
fn len_of(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// One node's log of one actor it holds, as it serves it, each row decoded.
struct Log {
    node: u64,
    actor: String,
    commits: Rc<Vec<CommitRecord>>,
}

/// What the run's looks saw of each node's log of each actor: the logs read, oldest first, each read up to where the next
/// starts. Added for t-v2-actor-db-cap: a record actor's log starts at its checkpoint P past 0 once that checkpoint takes
/// the commits before P out (S-LOG-10), and the journal judges read those commits as the looks before saw them.
#[derive(Debug, Default)]
struct History {
    seen_logs: RefCell<BTreeMap<(u64, String), SeenLogs>>,
}

/// The logs the looks read of one node's log of one actor, oldest first, named for clippy's type_complexity.
type SeenLogs = Vec<Rc<Vec<CommitRecord>>>;

/// The logs a look saw of one node's log below where it now starts, oldest first, each with the position its reading
/// stops before: the next one's start, or where the log now starts.
type Below = Vec<(Rc<Vec<CommitRecord>>, u64)>;

impl History {
    /// What the looks before saw of this node's log of this actor below where `commits` starts, when it starts at its
    /// checkpoint P past 0 (inv_no_gap's `view_starts_at`), and nothing for any other log, which is judged as it stands;
    /// then `commits` is kept as what this look saw, a log with no commits changing nothing kept. A log that starts past
    /// 0 elsewhere is read from its first commit, as before; inv_no_gap names where it starts. `None` when the read of its
    /// checkpoint rows failed: the log is kept unread (`Unread::keep`), and judged and kept at a later look that reads
    /// both. A lock a handler's panic poisoned breaks the look.
    fn below(
        &self,
        seen: &dyn Sees,
        unread: &Unread,
        (node, actor): (u64, &str),
        commits: &Rc<Vec<CommitRecord>>,
    ) -> Result<Option<Below>, String> {
        let Some(first) = commits.first().map(|commit| commit.position) else {
            return Ok(Some(vec![]));
        };
        let keys = if first == 0 {
            vec![]
        } else {
            match seen.checkpoints(node, actor) {
                Ok(keys) => keys.unwrap_or_default(),
                Err(LogUnread::Poisoned(why)) => return Err(why),
                Err(LogUnread::Failed(why)) => {
                    unread.keep((node, actor), why)?;
                    return Ok(None);
                }
            }
        };
        let starts = view_starts_at(actor, commits.as_slice(), &keys).unwrap_or(0);
        let mut logs = self.seen_logs.try_borrow_mut().map_err(|_| in_use())?;
        let kept = logs.entry((node, actor.to_owned())).or_default();
        let mut below = vec![];
        if starts == 0 {
            kept.clear();
        } else {
            kept.retain(|log| log.first().is_some_and(|commit| commit.position < starts));
            let mut ends: Vec<u64> = kept
                .iter()
                .skip(1)
                .filter_map(|log| log.first())
                .map(|commit| commit.position)
                .collect();
            ends.push(starts);
            below = kept.iter().cloned().zip(ends).collect();
        }
        kept.push(Rc::clone(commits));
        Ok(Some(below))
    }
}

/// The commits of these logs, in order, each read up to where its reading stops.
fn earlier(below: &Below) -> impl Iterator<Item = &CommitRecord> {
    below
        .iter()
        .flat_map(|(log, stops)| log.iter().take_while(move |commit| commit.position < *stops))
}

/// Each node's log of each actor it holds, as that node serves it, and each one an earlier look could not read: a read
/// that fails, whatever failed, is kept for a later look (`Unread::look`), and a row that does not decode is broken.
/// Every row read is decoded, through what the run's looks decoded before (`Sees::commits_of`).
fn served(new: Option<&Seen<'_>>, seen: &dyn Sees, unread: &Unread) -> Result<Vec<Log>, String> {
    let read = match new {
        Some(new) => unread.look_at(new, seen, |_| None)?,
        None => unread.look(seen, |_| None)?,
    };
    let mut logs = vec![];
    for (node, actor, rows) in read {
        let (commits, failed) = seen.commits_of(node, &actor, &rows);
        if let Some((at, why)) = failed {
            return Err(format!("{actor} on node {node}: row {at} does not decode: {why:?}"));
        }
        logs.push(Log { node, actor, commits });
    }
    Ok(logs)
}

/// Where one door call stands in a log read so far: the position of its start and of its end, if journaled.
#[derive(Default)]
struct Journaled {
    started: Option<u64>,
    ended: Option<u64>,
}

/// One door call a log journals twice, or ends before it starts, or starts after it ended; each call whose journal is
/// read is handed to `judged` by its run's key and its place. The log is its history and then what it keeps, for one
/// that starts at its checkpoint (`History`; changed for t-v2-actor-db-cap).
fn door_calls_once<'a>(
    log: impl IntoIterator<Item = &'a CommitRecord>,
    mut judged: impl FnMut(&str, u32),
) -> Result<(), String> {
    let mut calls: BTreeMap<(&str, u32), Journaled> = BTreeMap::new();
    for commit in log {
        for entry in &commit.door_journal {
            let (DoorEntry::Started { key, place, .. } | DoorEntry::Ended { key, place, .. }) = entry;
            judged(key, *place);
            match entry {
                DoorEntry::Started { key, place, .. } => {
                    let call = calls.entry((key.as_str(), *place)).or_default();
                    if let Some(ended) = call.ended {
                        return Err(format!(
                            "the call at place {place} of run {key} starts at position {} after it ended at {ended}: a \
                             replay sent it again",
                            commit.position
                        ));
                    }
                    if let Some(started) = call.started {
                        return Err(format!(
                            "the call at place {place} of run {key} starts at position {} and at {started}",
                            commit.position
                        ));
                    }
                    call.started = Some(commit.position);
                }
                DoorEntry::Ended { key, place, .. } => {
                    let call = calls.entry((key.as_str(), *place)).or_default();
                    if let Some(ended) = call.ended {
                        return Err(format!(
                            "the call at place {place} of run {key} ends at position {} and at {ended}",
                            commit.position
                        ));
                    }
                    if call.started.is_none() {
                        return Err(format!(
                            "the call at place {place} of run {key} ends at position {} with no start journaled before it",
                            commit.position
                        ));
                    }
                    call.ended = Some(commit.position);
                }
            }
        }
    }
    Ok(())
}

/// One module call whose outcome a log journals twice, or that a log journals and never asked; each call whose outcome
/// is read is handed to `judged` by its key. The log is its history and then what it keeps, for one that starts at its
/// checkpoint (`History`; changed for t-v2-actor-db-cap).
fn calls_end_once<'a>(
    log: impl IntoIterator<Item = &'a CommitRecord>,
    mut judged: impl FnMut(&str),
) -> Result<(), String> {
    let mut asked: BTreeSet<&str> = BTreeSet::new();
    let mut ended: BTreeMap<&str, u64> = BTreeMap::new();
    for commit in log {
        for call in &commit.asked_modules {
            asked.insert(call.key.as_str());
        }
        for entry in &commit.module_journal {
            judged(entry.key.as_str());
            if !asked.contains(entry.key.as_str()) {
                return Err(format!(
                    "position {} journals how module call {} ended, and no commit before it asked it",
                    commit.position, entry.key
                ));
            }
            if let Some(first) = ended.insert(entry.key.as_str(), commit.position) {
                return Err(format!(
                    "module call {} ends at position {} and at {first}",
                    entry.key, commit.position
                ));
            }
        }
    }
    Ok(())
}

/// Whether every module call that the log of an actor a node holds now asked has its outcome journaled there, as what
/// S-WORK-09 says comes in the end: a call's outcome, answered, failed or refused, is a commit of its log. It reads what
/// an observer sees at this one step and takes no time, so the quiet phase asks it again as its bound allows. A read
/// that fails, or a log not shown now, is "not yet", never skipped; a read that fails on a lock a handler's panic
/// poisoned, or a row that does not decode, is an error.
pub fn every_call_has_an_outcome(seen: &Observed<'_>) -> Result<bool, String> {
    for node in seen.nodes() {
        for actor in seen.holding(node) {
            let rows = match seen.log_rows(node, &actor) {
                Ok(Some(rows)) => rows,
                // Not shown now, or a read that failed: not yet, never skipped, as the quiet phase asks again.
                Ok(None) | Err(LogUnread::Failed(_)) => return Ok(false),
                Err(LogUnread::Poisoned(why)) => return Err(why),
            };
            let mut asked: BTreeSet<String> = BTreeSet::new();
            for (at, (_, row)) in rows.iter().enumerate() {
                let commit = CommitRecord::from_row(row)
                    .map_err(|why| format!("{actor} on node {node}: row {at} does not decode: {why:?}"))?;
                asked.extend(commit.asked_modules.iter().map(|call| call.key.clone()));
                for entry in &commit.module_journal {
                    asked.remove(&entry.key);
                }
            }
            if !asked.is_empty() {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
