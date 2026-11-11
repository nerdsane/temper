//! What a module call and a calling module's run keep, as an observer reads them (S-MODULE-11, S-COMMIT-05, S-WORK-09):
//! each door call a run makes is journaled once before it is sent and ends at most once, a replay of the run never starts
//! a call its log has already ended, each module call comes to at most one outcome, and the outside world hears each
//! call's request at most once, and only one a log journaled as started. These name no SPEC promise in `covers` until a
//! plant another hand writes shows each failing within the gate's seeds (run/unit-notes/suite-coverage.md).
//!
//! Each node's log of each actor it holds is read, as that node serves it (`Observed::held`), so a run's record that no
//! client asked of is judged too. A read the storm's own disk fault failed shows nothing to judge at this step
//! (`Observed::log_rows`) and is read again at a later one, so this defers it and never skips it: whatever needs every
//! log, such as whether a request the outside world heard has a journaled start, waits for a step at which every log
//! read. Any other failed read, or a row that does not decode, breaks the run. This keeps nothing between steps.
use std::collections::{BTreeMap, BTreeSet};

use super::invariant::{Broken, Invariant, Observed, SpecId};
use temper_egress::effects::KEY_HEADER;
use temper_ir::kinds::door::{Door, Reach};
use temper_ir::kinds::module::ModuleForm;
use temper_ir::values::Name;
use temper_kernel::commit::CommitRecord;
use temper_kernel::module_call::{DoorEntry, door_call_key};

/// Each door call a run makes is journaled as started at most once and ended at most once, its end after its start, and
/// no start comes after its end: a run replayed from its journal is handed what the journal holds, and never sends again.
pub struct DoorCallsJournaledOnce;

/// Each module call comes to at most one outcome in its log: a run that ends twice, on two holders, journals the first.
pub struct EachCallEndsOnce;

/// The outside world hears each door call of a calling module's run at most once, by the key it goes out under
/// (`temper_kernel::module_call::door_call_key`), and only a call some log journaled as started: a destination that does
/// not honour keys would see a second request as a second effect. It reads only requests to a destination a calling
/// module of a held actor's app declares, as that app's bundle names its host.
pub struct SendsOnceAJournaledStart;

impl Invariant for DoorCallsJournaledOnce {
    fn name(&self) -> &'static str {
        "door_calls_journaled_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let (logs, _) = served(seen).map_err(|what| broken(self.name(), what))?;
        for Log { node, actor, commits } in &logs {
            door_calls_once(commits).map_err(|what| broken(self.name(), format!("{actor} on node {node}: {what}")))?;
        }
        Ok(())
    }
}

impl Invariant for EachCallEndsOnce {
    fn name(&self) -> &'static str {
        "each_call_ends_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let (logs, _) = served(seen).map_err(|what| broken(self.name(), what))?;
        for Log { node, actor, commits } in &logs {
            calls_end_once(commits).map_err(|what| broken(self.name(), format!("{actor} on node {node}: {what}")))?;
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
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let (logs, deferred) = served(seen).map_err(|what| broken(self.name(), what))?;
        let mut started: BTreeSet<String> = BTreeSet::new();
        let mut hosts: BTreeSet<String> = BTreeSet::new();
        for Log { actor, commits, .. } in &logs {
            hosts.extend(calling_hosts(seen, actor));
            for commit in commits {
                for entry in &commit.door_journal {
                    if let DoorEntry::Started { key, place, .. } = entry {
                        let sent = door_call_key(key, *place)
                            .map_err(|why| broken(self.name(), format!("{actor}: run {key} names no key: {why:?}")))?;
                        started.insert(sent);
                    }
                }
            }
        }
        let mut heard: BTreeMap<String, usize> = BTreeMap::new();
        for request in seen.outside_heard() {
            let to_a_calling_module = request.tls_name.as_ref().is_some_and(|host| hosts.contains(host));
            if !to_a_calling_module {
                continue;
            }
            for key in request.header(KEY_HEADER) {
                *heard.entry(key.to_owned()).or_default() += 1;
            }
        }
        for (key, times) in &heard {
            if *times > 1 {
                return Err(broken(
                    self.name(),
                    format!("the outside world heard door call {key} {times} times"),
                ));
            }
            // A start not read at this step, its log's read deferred, may hold it: that waits for a step that reads all.
            if !deferred && !started.contains(key) {
                return Err(broken(
                    self.name(),
                    format!("the outside world heard door call {key}, which no log journals as started"),
                ));
            }
        }
        Ok(())
    }
}

/// The hosts of the destinations a calling module of this actor's app declares, as its bundle names them.
fn calling_hosts(seen: &Observed<'_>, actor: &str) -> Vec<String> {
    let Some(app) = seen.app_served(actor) else {
        return vec![];
    };
    let named: BTreeSet<&str> = app
        .module_contracts
        .iter()
        .filter_map(|contract| match &contract.form {
            ModuleForm::Calling { destinations } => Some(destinations.iter().map(Name::as_str)),
            ModuleForm::Pure => None,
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

/// One node's log of one actor it holds, as it serves it, each row decoded.
struct Log {
    node: u64,
    actor: String,
    commits: Vec<CommitRecord>,
}

/// Each node's log of each actor it holds, as it serves it, and whether any read was deferred.
fn served(seen: &Observed<'_>) -> Result<(Vec<Log>, bool), String> {
    let mut logs = vec![];
    let mut deferred = false;
    for node in seen.nodes() {
        for actor in seen.held(node) {
            let Some(rows) = seen.log_rows(node, &actor)? else {
                deferred = true;
                continue;
            };
            let mut log = Vec::with_capacity(rows.len());
            for (at, (_, row)) in rows.iter().enumerate() {
                log.push(
                    CommitRecord::from_row(row)
                        .map_err(|why| format!("{actor} on node {node}: row {at} does not decode: {why:?}"))?,
                );
            }
            logs.push(Log {
                node,
                actor,
                commits: log,
            });
        }
    }
    Ok((logs, deferred))
}

/// Where one door call stands in a log read so far: the position of its start and of its end, if journaled.
#[derive(Default)]
struct Journaled {
    started: Option<u64>,
    ended: Option<u64>,
}

/// One door call a log journals twice, or ends before it starts, or starts after it ended.
fn door_calls_once(log: &[CommitRecord]) -> Result<(), String> {
    let mut calls: BTreeMap<(&str, u32), Journaled> = BTreeMap::new();
    for commit in log {
        for entry in &commit.door_journal {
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

/// One module call whose outcome a log journals twice, or that a log journals and never asked.
fn calls_end_once(log: &[CommitRecord]) -> Result<(), String> {
    let mut asked: BTreeSet<&str> = BTreeSet::new();
    let mut ended: BTreeMap<&str, u64> = BTreeMap::new();
    for commit in log {
        for call in &commit.asked_modules {
            asked.insert(call.key.as_str());
        }
        for entry in &commit.module_journal {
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
/// an observer sees at this one step and takes no time, so the quiet phase asks it again as its bound allows. A read the
/// storm's own disk fault failed is "not yet", never skipped; any other failed read, or a row that does not decode, is
/// an error.
pub fn every_call_has_an_outcome(seen: &Observed<'_>) -> Result<bool, String> {
    for node in seen.nodes() {
        for actor in seen.holding(node) {
            let Some(rows) = seen.log_rows(node, &actor)? else {
                return Ok(false);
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
