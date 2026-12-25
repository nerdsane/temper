//! Independent observers of applied store operations and the client history.
//!
//! The audit reads keys and change files with `replay.rs` and makes its own choices,
//! so it agrees with storage only when storage is right. It reads no state of `Storage`.
use super::replay::{
    ActorState, FileKey, apply, parse_file_key, read_header, read_image, rebuild_commit,
    rebuild_image, rebuild_state,
};
use super::{Activation, BTreeMap, BTreeSet, IoId, Operation, Process, RequestId, Response};
use temperd_execution::Outcome;
use temperd_ownership::{Owner, actor_prefix, owner_key};
use temperd_storage::names::Plan;

#[derive(Clone, Debug)]
pub struct Call {
    pub node: u64,
    pub actor: String,
    pub write: bool,
    invoked: usize,
    handled: Option<(Activation, Vec<u64>)>,
    returned: Option<usize>,
    /// Its handler rolled back, or its database went away, and its client saw an error.
    failed: bool,
    /// The newest file its changes need.
    bound: Option<u64>,
    /// A handler began to run it.
    started: bool,
    /// How it ended, as its caller saw it. A call is over when this is set.
    outcome: Option<Ended>,
}

/// How a call ended, as its caller saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    Reply,
    HandlerError,
    /// The node lost the actor, or died. The handler may have run.
    Unknown,
    /// No handler ran.
    Refused,
}
impl Call {
    pub(super) const fn handled_view(&self) -> Option<&(Activation, Vec<u64>)> {
        self.handled.as_ref()
    }
    /// The history this call returned to its client.
    #[must_use]
    pub fn reply(&self) -> Option<&[u64]> {
        if self.failed {
            return None;
        }
        self.returned
            .and(self.handled.as_ref())
            .map(|(_, v)| v.as_slice())
    }
    /// How the call ended, if it has.
    #[must_use]
    pub const fn ended(&self) -> Option<Ended> {
        self.outcome
    }
    /// A handler began to run this call.
    #[must_use]
    pub const fn started(&self) -> bool {
        self.started
    }
    #[must_use]
    pub const fn pending(&self) -> bool {
        self.handled.is_none() && !self.failed
    }
    #[must_use]
    pub const fn failed(&self) -> bool {
        self.failed
    }
}

#[derive(Debug, Default)]
struct Certificate {
    eligible: BTreeSet<u64>,
    owner: Option<Owner>,
}

/// What a restore's listing looked like, for the coverage counters.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RestoreShape {
    pub later_snapshot: bool,
    pub gap: bool,
    pub skipped_empty_epoch: bool,
}

/// The audit's own restore choice: the epoch and the TXIDs to apply.
type Choice = (u64, Vec<u64>);
/// Actor prefix and epoch.
type Slot = (String, u64);

#[derive(Debug, Default)]
pub struct Audit {
    pub(super) calls: BTreeMap<u64, Call>,
    claims: BTreeMap<(String, u64), Process>,
    latest_claim: BTreeMap<String, u64>,
    /// Each epoch's applied files, and what they rebuild to.
    files: BTreeMap<Slot, BTreeMap<u64, Vec<u8>>>,
    histories: BTreeMap<Slot, Vec<u64>>,
    /// Each epoch's owner's commits: the log as of each sequence number.
    locals: BTreeMap<Slot, BTreeMap<u64, Vec<u64>>>,
    /// The commit each pass reported, which the file's own pages have to agree with.
    reported: BTreeMap<(Slot, u64), u64>,
    /// What an eviction left behind, for comparing with a later reuse.
    finals: BTreeMap<Slot, ActorState>,
    /// The keys each restore in progress has received, by process and actor prefix.
    listings: BTreeMap<(Process, String), Vec<FileKey>>,
    checks: BTreeMap<RequestId, Certificate>,
    /// Keep running after a violation, so that a journal from a faulty run can
    /// reach trace validation, which then has to find the fault by itself.
    pub record_only: bool,
    /// Violations seen in record-only mode.
    pub overruled: Vec<String>,
    /// The message that sent each outgoing message.
    sent_by: BTreeMap<u64, u64>,
    /// Each activation's newest ticket to leave.
    last_ticket: BTreeMap<Slot, u64>,
    /// The rules for durable timers, in `timers_audit.rs`.
    pub timers: super::timers_audit::TimerAudit,
    /// The cluster runs some other actor than the test actor. Its messages and rows say nothing
    /// this audit can read, so it checks what holds for any actor: who may write which file, that
    /// files rebuild to every row their owner had, one handler at a time on a node, tickets in order,
    /// that a reply and its sends leave only after a passed check begun once it was durable, the timer
    /// rules.
    pub(super) opaque: bool,
    /// What such an actor's handlers left in the gate, by process and its name for the message.
    opaque_replies: BTreeMap<(Process, u64), OpaqueReply>,
    /// The hash of every row such an actor's owner held, at each commit.
    rows_at: BTreeMap<Slot, BTreeMap<u64, u64>>,
    /// The commits whose owner's rows an observer could not read, its disk changed where it lay: their files are held
    /// to their log and commit number, not to rows no read saw.
    rows_unread: BTreeSet<(Slot, u64)>,
}

/// A reply or an error of an actor this audit cannot read.
#[derive(Clone, Debug)]
struct OpaqueReply {
    activation: Activation,
    failed: bool,
    /// The file that holds everything it read and wrote.
    bound: Option<u64>,
    released: bool,
}
impl Audit {
    pub(super) fn for_actor(opaque: bool) -> Self {
        Self {
            opaque,
            ..Self::default()
        }
    }
    fn reject(&mut self, violation: impl Into<String>) -> Result<(), String> {
        let violation = violation.into();
        if self.record_only {
            self.overruled.push(violation);
            Ok(())
        } else {
            Err(violation)
        }
    }
    #[must_use]
    pub fn call(&self, id: u64) -> Option<&Call> {
        self.calls.get(&id)
    }
    pub(super) fn invoke(
        &mut self,
        node: u64,
        actor: String,
        id: u64,
        write: bool,
        at: usize,
    ) -> Result<(), String> {
        if self.opaque {
            return Ok(());
        }
        if self.calls.contains_key(&id) {
            return Err(format!("reused client ID {id}"));
        }
        self.calls.insert(
            id,
            Call {
                node,
                actor,
                write,
                invoked: at,
                handled: None,
                returned: None,
                failed: false,
                bound: None,
                started: false,
                outcome: None,
            },
        );
        Ok(())
    }
    /// A message reached Execution through Messaging. It may come in again only after its last
    /// attempt ended with a refusal, because only a refusal proves that nothing ran.
    pub(super) fn attempt(
        &mut self,
        node: u64,
        actor: String,
        id: u64,
        write: bool,
        at: usize,
    ) -> Result<(), String> {
        if self.opaque {
            return Ok(());
        }
        let Some(call) = self.calls.get_mut(&id) else {
            return self.invoke(node, actor, id, write, at);
        };
        let proved = call.outcome == Some(Ended::Refused) && !call.started;
        call.node = node;
        call.outcome = None;
        if proved {
            Ok(())
        } else {
            self.reject(format!(
                "message {id} came in again before a refusal ended its last attempt"
            ))
        }
    }
    pub(super) fn violation(&mut self, text: String) -> Result<(), String> {
        self.reject(text)
    }
    /// This message, if its handler succeeds, sends `out`.
    pub(super) fn sends(&mut self, out: u64, by: u64) {
        self.sent_by.insert(out, by);
    }
    /// A handler started: one at a time on each node, once for each message, and with an
    /// instance whose memory is what the database says.
    pub(super) fn handler_started(
        &mut self,
        id: u64,
        another_is_live: bool,
        memory: Option<&[u64]>,
        saved: &[u64],
    ) -> Result<(), String> {
        if another_is_live {
            self.reject(format!("message {id} started beside a live handler"))?;
        }
        if self.opaque {
            return Ok(());
        }
        if memory != Some(saved) {
            self.reject(format!(
                "message {id} started on an instance holding {memory:?}, and saved state is {saved:?}"
            ))?;
        }
        let call = self.calls.get_mut(&id).ok_or("started an unknown call")?;
        let again = call.started;
        let refused = call.outcome == Some(Ended::Refused);
        call.started = true;
        if again {
            self.reject(format!("message {id} started twice"))?;
        }
        if refused {
            self.reject(format!("message {id} started after it was refused"))?;
        }
        Ok(())
    }
    /// A handler failed and rolled back. Its error waits in the gate like a reply, behind
    /// the state its text could reveal, so that is its view.
    pub(super) fn held_error(&mut self, a: &Activation, id: u64) -> Result<(), String> {
        if self.opaque {
            self.opaque_held(a, id, true);
            return Ok(());
        }
        let local = self.locals.get(&(actor_prefix(&a.actor), a.epoch));
        let view = local
            .and_then(|l| l.values().next_back())
            .cloned()
            .unwrap_or_default();
        let call = self.calls.get_mut(&id).ok_or("failed an unknown call")?;
        call.failed = true;
        call.handled = Some((a.clone(), view));
        Ok(())
    }
    /// An activation's tickets leave in the order they were made.
    pub(super) fn ticket_left(&mut self, a: &Activation, ticket: u64) -> Result<(), String> {
        let slot = (actor_prefix(&a.actor), a.epoch);
        let last = self.last_ticket.insert(slot, ticket);
        if last.is_some_and(|last| last >= ticket) {
            self.reject(format!(
                "ticket {ticket} left after ticket {}",
                last.unwrap_or(0)
            ))?;
        }
        Ok(())
    }
    fn end(&mut self, id: u64, ended: Ended) -> Result<(), String> {
        let call = self.calls.get_mut(&id).ok_or("ended an unknown call")?;
        let before = call.outcome.replace(ended);
        if let Some(before) = before {
            self.reject(format!(
                "message {id} ended twice: {before:?}, then {ended:?}"
            ))?;
        }
        Ok(())
    }
    /// The executor told a caller how its message ended.
    pub(super) fn outcome(
        &mut self,
        process: Process,
        id: u64,
        outcome: &Outcome,
    ) -> Result<(), String> {
        if self.opaque {
            let reply = self.opaque_replies.get(&(process, id));
            let left = |failed: bool| reply.is_some_and(|r| r.released && r.failed == failed);
            return match outcome {
                Outcome::Ok(_) if !left(false) => {
                    self.reject(format!("message {id} got a reply that was never released"))
                }
                Outcome::HandlerError(_) if !left(true) => {
                    self.reject(format!("message {id} got an error that was never released"))
                }
                _ => Ok(()),
            };
        }
        let call = self.calls.get(&id).ok_or("replied to an unknown call")?;
        let released = call.returned.is_some();
        match outcome {
            Outcome::Ok(_) => {
                if !released || call.failed {
                    self.reject(format!("message {id} got a reply that was never released"))?;
                }
                self.end(id, Ended::Reply)
            }
            Outcome::HandlerError(_) => {
                if !released || !call.failed {
                    self.reject(format!("message {id} got an error that was never released"))?;
                }
                self.end(id, Ended::HandlerError)
            }
            Outcome::Unknown(_) => self.end(id, Ended::Unknown),
        }
    }
    /// A message was refused. No handler may have run for it.
    pub(super) fn refused(&mut self, id: u64) -> Result<(), String> {
        if self.opaque {
            return Ok(());
        }
        let call = self.calls.get(&id).ok_or("refused an unknown call")?;
        if call.started {
            self.reject(format!(
                "message {id} was refused after its handler started"
            ))?;
        }
        self.end(id, Ended::Refused)
    }
    /// A message a handler sent left. It may leave only with a released success.
    pub(super) fn delivered(&mut self, _node: u64, from: &str, out: u64) -> Result<(), String> {
        if self.opaque {
            return Ok(());
        }
        let Some(by) = self.sent_by.get(&out).copied() else {
            return self.reject(format!("{from} sent message {out}, which no handler sent"));
        };
        let Some(call) = self.calls.get(&by) else {
            return self.reject(format!("message {out} came from an unknown call"));
        };
        if call.failed {
            return self.reject(format!("failed message {by} sent message {out}"));
        }
        if call.returned.is_none() {
            return self.reject(format!(
                "message {out} left before message {by} was released"
            ));
        }
        Ok(())
    }
    /// A message a handler of an actor this audit cannot read sent left, with the runs that sent it,
    /// each named by its message, which is `None` for a timer's. It may leave only with a released
    /// success, and each run's copy leaves once.
    pub(super) fn delivered_opaque(
        &mut self,
        process: Process,
        from: &str,
        out: u64,
        runs: Option<&mut Vec<Option<u64>>>,
    ) -> Result<(), String> {
        let Some(runs) = runs else {
            return self.reject(format!("{from} sent message {out}, which no handler sent"));
        };
        let released = |by: &Option<u64>| {
            by.is_none_or(|id| {
                let reply = self.opaque_replies.get(&(process, id));
                reply.is_some_and(|r| r.released && !r.failed)
            })
        };
        let Some(at) = runs.iter().position(released) else {
            return self.reject(format!(
                "message {out} left before its run's reply was released"
            ));
        };
        runs.remove(at);
        Ok(())
    }
    /// A node died. Every caller waiting on it sees its connection break.
    pub(super) fn node_died(&mut self, node: u64) {
        for call in self.calls.values_mut() {
            if call.node == node && call.outcome.is_none() {
                call.outcome = Some(Ended::Unknown);
            }
        }
    }
    /// How many calls ended, and how many of them with a reply.
    #[must_use]
    pub fn calls_ended(&self) -> (usize, usize) {
        let ended = self.calls.values().filter(|c| c.outcome.is_some()).count();
        let replies = self
            .calls
            .values()
            .filter(|c| c.outcome == Some(Ended::Reply))
            .count();
        (ended, replies)
    }
    /// Messages that have no outcome yet.
    #[must_use]
    pub fn unfinished(&self) -> Vec<u64> {
        self.calls
            .iter()
            .filter(|(_, c)| c.outcome.is_none())
            .map(|(id, _)| *id)
            .collect()
    }
    /// A handler committed. For a write, `seq` is the commit it made.
    pub(super) fn handled(
        &mut self,
        a: &Activation,
        id: u64,
        view: Vec<u64>,
        seq: u64,
    ) -> Result<(), String> {
        if self.claims.get(&(owner_key(&a.actor), a.epoch)) != Some(&a.holder) {
            self.reject("handled without a successful claim")?;
        }
        if self.opaque {
            self.commit_with_no_call(a, seq);
            self.opaque_held(a, id, false);
            return Ok(());
        }
        let call = self.calls.get_mut(&id).ok_or("handled an unknown call")?;
        call.handled = Some((a.clone(), view.clone()));
        let write = call.write;
        let local = self
            .locals
            .entry((actor_prefix(&a.actor), a.epoch))
            .or_default();
        let before = local.values().next_back().cloned().unwrap_or_default();
        let expected = if write {
            local.insert(seq, view.clone());
            [before.as_slice(), &[id]].concat()
        } else {
            // It may have changed something else, such as a timer, which raises the number.
            local.entry(seq).or_insert_with(|| before.clone());
            before
        };
        if view != expected {
            self.reject(format!(
                "handler {id} saw {view:?}, but its owner's commits make {expected:?}"
            ))?;
        }
        Ok(())
    }
    fn opaque_held(&mut self, a: &Activation, id: u64, failed: bool) {
        let reply = OpaqueReply {
            activation: a.clone(),
            failed,
            bound: None,
            released: false,
        };
        self.opaque_replies.insert((a.holder, id), reply);
    }
    /// What every row of an actor this audit cannot read hashed to at this commit.
    pub(super) fn owner_rows(&mut self, a: &Activation, seq: u64, rows: u64) {
        let slot = (actor_prefix(&a.actor), a.epoch);
        self.rows_at.entry(slot).or_default().insert(seq, rows);
    }
    /// This commit's owner's rows did not read, its disk changed where it lay.
    pub(super) fn owner_rows_unread(&mut self, a: &Activation, seq: u64) {
        let slot = (actor_prefix(&a.actor), a.epoch);
        self.rows_unread.insert((slot, seq));
    }
    /// A run with no caller committed. It leaves the log as it was.
    pub(super) fn commit_with_no_call(&mut self, a: &Activation, seq: u64) {
        let local = self
            .locals
            .entry((actor_prefix(&a.actor), a.epoch))
            .or_default();
        let before = local.values().next_back().cloned().unwrap_or_default();
        local.entry(seq).or_insert(before);
    }
    /// This handler's transaction rolled back.
    pub(super) fn aborted(&mut self, id: u64) -> Result<(), String> {
        let call = self.calls.get_mut(&id).ok_or("aborted an unknown call")?;
        call.failed = true;
        Ok(())
    }
    /// A state holds both of a write's rows or neither, and nothing rolled back.
    fn whole(&self, state: &ActorState) -> Option<String> {
        let logged: BTreeSet<u64> = state.log.iter().copied().collect();
        if logged != state.blobs {
            return Some(format!(
                "a state holds part of a transaction: log {:?}, large rows {:?}",
                state.log, state.blobs
            ));
        }
        logged
            .iter()
            .find(|id| !self.calls.get(id).is_some_and(|c| c.write && !c.failed))
            .map(|id| format!("a state holds call {id}, which wrote nothing that stays"))
    }
    fn history(&self, a: &Activation) -> Option<&Vec<u64>> {
        self.histories.get(&(actor_prefix(&a.actor), a.epoch))
    }

    /// A page of a restore's listing reached its process.
    /// The prefix is the actor's whole folder, `.../e`, or one epoch's, `.../e<epoch>/` (v2's own patch,
    /// t-v2-large-actor-read): an actor's segment holds no slash, so the last `/e` starts its epochs either way. Whether
    /// the plan's epoch is the one the whole bucket calls for is held by [`Self::restored`]: no reply of an earlier
    /// epoch may be missing from what it installs.
    pub(super) fn listed(&mut self, process: Process, prefix: &str, first: bool, keys: &[String]) {
        let actor = prefix
            .trim_end_matches('/')
            .rsplit_once("/e")
            .map_or(prefix, |(actor, _)| actor)
            .to_owned();
        let seen = self.listings.entry((process, actor)).or_default();
        if first {
            seen.clear();
        }
        seen.extend(keys.iter().filter_map(|key| parse_file_key(key)));
    }
    /// Storage says the local database is ready, and `local` is what it holds.
    pub(super) fn installed(
        &mut self,
        a: &Activation,
        reused: bool,
        plan: Option<&Plan>,
        local: &ActorState,
        seq: u64,
    ) -> Result<RestoreShape, String> {
        let prefix = actor_prefix(&a.actor);
        let mut shape = RestoreShape::default();
        self.locals
            .entry((prefix.clone(), a.epoch))
            .or_default()
            .insert(seq, local.log.clone());
        if let Some(broken) = self.whole(local) {
            self.reject(format!("the installed database: {broken}"))?;
        }
        if reused {
            self.reused(a, &prefix, local)?;
        } else {
            let listed = self
                .listings
                .remove(&(a.holder, prefix.clone()))
                .unwrap_or_default();
            let choice = choose_restore(&listed);
            shape = shape_of(a, &listed, choice.as_ref());
            let planned = plan.map(|p| {
                let txids = p.objects.iter().map(|n| n.txid).collect();
                (p.epoch, txids)
            });
            if planned != choice {
                self.reject(format!(
                    "the restore chose {planned:?}, and its listing calls for {choice:?}"
                ))?;
            }
            if let Some(expected) = self.rebuild_choice(&prefix, choice.as_ref())
                && expected != *local
            {
                self.reject(format!(
                    "the installed database holds {local:?}, and its files rebuild to {expected:?}"
                ))?;
            }
        }
        self.restored(a, &local.log)?;
        Ok(shape)
    }
    /// What the chosen files rebuild to, or an empty actor if none were chosen.
    /// `None` when they cannot be read, which is reported when they landed.
    fn rebuild_choice(&self, prefix: &str, choice: Option<&Choice>) -> Option<ActorState> {
        let Some((epoch, txids)) = choice else {
            return Some(ActorState::default());
        };
        let files = self.files.get(&(prefix.to_owned(), *epoch))?;
        let bytes: Option<Vec<&[u8]>> = txids
            .iter()
            .map(|txid| files.get(txid).map(Vec::as_slice))
            .collect();
        read_image(apply(bytes?.into_iter()).ok()?).ok()
    }
    /// The local file may only be used if this process stored the final snapshot of
    /// the epoch just before this one and the file still says the same.
    fn reused(&mut self, a: &Activation, prefix: &str, local: &ActorState) -> Result<(), String> {
        let before = a.epoch.saturating_sub(1);
        if self.claims.get(&(owner_key(&a.actor), before)) != Some(&a.holder) {
            self.reject("reused a local file after a restart or after another owner")?;
        }
        match self.finals.get(&(prefix.to_owned(), before)) {
            Some(stored) if stored == local => Ok(()),
            Some(stored) => self.reject(format!(
                "a reused file holds {local:?}, and the final snapshot holds {stored:?}"
            )),
            None => self.reject("reused a local file with no final snapshot stored"),
        }
    }
    /// A restore must hold every reply from an epoch below its own. A newer owner's reply
    /// may be missing, because a superseded restore can still finish: nothing it
    /// serves gets past its ownership check.
    fn restored(&mut self, a: &Activation, view: &[u64]) -> Result<(), String> {
        let lost = self
            .calls
            .values()
            .filter(|c| c.actor == a.actor)
            .filter(|c| c.handled.as_ref().is_some_and(|(h, _)| h.epoch < a.epoch))
            .any(|c| c.reply().is_some_and(|v| !view.starts_with(v)));
        if lost {
            self.reject("restore lost acknowledged history")?;
        }
        Ok(())
    }

    /// What a restore of this actor would return now: the newest epoch with a TXID 1, as this
    /// audit chooses it, and the image its unbroken run rebuilds to.
    pub(super) fn restorable_image(&self, prefix: &str) -> Result<Option<(u64, Vec<u8>)>, String> {
        let newest = self
            .files
            .iter()
            .filter(|((p, _), files)| p == prefix && files.contains_key(&1))
            .map(|((_, epoch), _)| *epoch)
            .max();
        let Some(epoch) = newest else {
            return Ok(None);
        };
        let files = &self.files[&(prefix.to_owned(), epoch)];
        Ok(rebuild_image(files)?.map(|image| (epoch, image)))
    }
    /// A pass reports which commit its file brings the database up to.
    pub(super) fn built(&mut self, a: &Activation, txid: u64, seq: u64) {
        let slot = (actor_prefix(&a.actor), a.epoch);
        self.reported.insert((slot, txid), seq);
    }
    /// Storage says this reply's changes are all in files through `txid`.
    pub(super) fn bound(&mut self, a: &Activation, id: u64, txid: u64) -> Result<(), String> {
        if self.opaque {
            let Some(reply) = self.opaque_replies.get_mut(&(a.holder, id)) else {
                return self.reject(format!("bound {id}, which no handler left in the gate"));
            };
            reply.bound = Some(txid);
            return Ok(());
        }
        let call = self.calls.get_mut(&id).ok_or("bound an unknown call")?;
        call.bound = Some(txid);
        Ok(())
    }
    /// Storage says the bucket holds every file through `txid`.
    pub(super) fn durable(&mut self, a: &Activation, txid: u64) -> Result<(), String> {
        let files = self.files.get(&(actor_prefix(&a.actor), a.epoch));
        if !(1..=txid).all(|t| files.is_some_and(|f| f.contains_key(&t))) {
            self.reject(format!("TXID {txid} reported durable before S3 held it"))?;
        }
        Ok(())
    }
    /// Storage says everything is stored. The newest file must be a snapshot holding
    /// every commit this owner made.
    pub(super) fn final_stored(&mut self, a: &Activation) -> Result<(), String> {
        let slot = (actor_prefix(&a.actor), a.epoch);
        let files = self.files.get(&slot).cloned().unwrap_or_default();
        let snapshot = files
            .values()
            .next_back()
            .is_some_and(|bytes| read_header(bytes).is_ok_and(|h| h.snapshot));
        if !snapshot {
            self.reject("a final file that is not a snapshot")?;
        }
        let state = rebuild_state(&files).ok().flatten().unwrap_or_default();
        let local = self.locals.get(&slot).and_then(|l| l.values().next_back());
        if local != Some(&state.log) {
            self.reject(format!(
                "the final snapshot holds {:?}, and its owner committed {local:?}",
                state.log
            ))?;
        }
        let newest = self
            .locals
            .get(&slot)
            .and_then(|l| l.keys().next_back())
            .copied();
        let unread = newest.is_some_and(|seq| self.rows_unread.contains(&(slot.clone(), seq)));
        if self.opaque && !unread {
            let rows = self.rows_at.get(&slot).and_then(|r| r.values().next_back());
            if rows != Some(&state.rows) {
                self.reject(format!(
                    "the final snapshot's rows hash to {:x}, and its owner's to {rows:x?}",
                    state.rows
                ))?;
            }
        }
        self.finals.insert(slot, state);
        Ok(())
    }

    /// Freeze which replies a passing result of this GET could justify.
    pub(super) fn submitted(&mut self, id: RequestId, op: &Operation) {
        let Operation::Get { key } = op else { return };
        if !key.ends_with("/owner.json") {
            return;
        }
        let eligible = if self.opaque {
            self.opaque_replies
                .iter()
                .filter(|((holder, _), reply)| {
                    let a = &reply.activation;
                    *holder == id.process
                        && !reply.released
                        && owner_key(&a.actor) == *key
                        && self.stored_through(a, reply.bound)
                })
                .map(|((_, message), _)| *message)
                .collect()
        } else {
            self.calls
                .iter()
                .filter_map(|(&i, c)| {
                    let (a, view) = c.handled.as_ref()?;
                    let stored = self.history(a)?;
                    (a.holder == id.process
                        && c.returned.is_none()
                        && owner_key(&a.actor) == *key
                        && stored.starts_with(view))
                    .then_some(i)
                })
                .collect()
        };
        self.checks.insert(
            id,
            Certificate {
                eligible,
                owner: None,
            },
        );
    }
    /// Every file of this activation through `txid` is in the bucket.
    fn stored_through(&self, a: &Activation, txid: Option<u64>) -> bool {
        let files = self.files.get(&(actor_prefix(&a.actor), a.epoch));
        txid.is_some_and(|txid| (1..=txid).all(|t| files.is_some_and(|f| f.contains_key(&t))))
    }
    /// Returns whether this was a write to an epoch older than the latest claim.
    pub(super) fn applied(
        &mut self,
        id: IoId,
        op: &Operation,
        r: &Response,
    ) -> Result<bool, String> {
        match (op, r) {
            (Operation::Put { key, bytes, .. }, Response::Stored { .. })
                if key.ends_with("/owner.json") =>
            {
                let owner: Owner = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
                if let Some(holder) = owner.holder {
                    if self
                        .claims
                        .insert((key.clone(), owner.epoch), holder)
                        .is_some_and(|old| old != holder)
                    {
                        self.reject("conflicting owners for one epoch")?;
                    }
                    let latest = self.latest_claim.entry(key.clone()).or_default();
                    *latest = owner.epoch.max(*latest);
                }
            }
            (Operation::Put { key, .. }, Response::Stored { .. }) if key.starts_with("wake/") => {}
            (Operation::Put { key, bytes, .. }, Response::Stored { .. }) => {
                let Some(file) = parse_file_key(key) else {
                    return Ok(false);
                };
                return self.file_landed(id, &file, bytes);
            }
            (Operation::Get { .. }, Response::Found { bytes, .. }) => {
                if let IoId::Core(id) = id
                    && let Some(c) = self.checks.get_mut(&id)
                {
                    c.owner = serde_json::from_slice(bytes).ok();
                }
            }
            _ => {}
        }
        Ok(false)
    }
    /// The object's folder and name, against who sent it and what it says it is.
    fn file_allowed(&mut self, id: IoId, file: &FileKey, bytes: &[u8]) -> Result<(), String> {
        let claim = (format!("{}/owner.json", file.actor_prefix), file.epoch);
        if self.claims.get(&claim) != Some(&id.process()) {
            self.reject(format!(
                "{:?} wrote into epoch {}, which it does not own",
                id.process(),
                file.epoch
            ))?;
        }
        match read_header(bytes) {
            Ok(h) if h.txid == file.txid && h.snapshot == file.snapshot => {}
            other => self.reject(format!("{file:?} holds a different file: {other:?}"))?,
        }
        if file.txid == 1 && !file.snapshot {
            self.reject("TXID 1 stored as a plain file")?;
        }
        let slot = (file.actor_prefix.clone(), file.epoch);
        let files = self.files.get(&slot);
        let replaced = files
            .and_then(|f| f.get(&file.txid))
            .is_some_and(|old| old != bytes);
        let skipped = file.txid > 1 && !files.is_some_and(|f| f.contains_key(&(file.txid - 1)));
        if replaced {
            self.reject(format!(
                "two different files for epoch {} TXID {}",
                file.epoch, file.txid
            ))?;
        }
        if skipped {
            self.reject(format!("TXID {} landed before the one below it", file.txid))?;
        }
        Ok(())
    }
    /// Returns whether this file's epoch is older than the latest claim.
    fn file_landed(&mut self, id: IoId, file: &FileKey, bytes: &[u8]) -> Result<bool, String> {
        self.file_allowed(id, file, bytes)?;
        let slot = (file.actor_prefix.clone(), file.epoch);
        let files = self.files.entry(slot.clone()).or_default();
        files.insert(file.txid, bytes.to_vec());
        let (state, seq) = match rebuild_commit(files) {
            Ok(Some(rebuilt)) => rebuilt,
            Ok(None) => return Ok(false),
            Err(e) => {
                self.reject(format!("stored files do not rebuild: {e}"))?;
                return Ok(false);
            }
        };
        if let Some(broken) = self.whole(&state) {
            self.reject(format!("epoch {}: {broken}", file.epoch))?;
        }
        self.matches_owner(&slot, file.txid, seq, &state)?;
        if self
            .histories
            .get(&slot)
            .is_some_and(|old| !state.log.starts_with(old))
        {
            self.reject("a file removed history an earlier file held")?;
        }
        // Views already delivered must stay in the epoch's history as files land.
        let lost = self
            .calls
            .values()
            .filter(|c| c.returned.is_some())
            .filter_map(|c| c.handled.as_ref())
            .filter(|(a, _)| actor_prefix(&a.actor) == file.actor_prefix && a.epoch == file.epoch)
            .any(|(_, view)| !state.log.starts_with(view));
        if lost {
            self.reject("upload lost a delivered view")?;
        }
        self.histories.insert(slot, state.log);
        Ok(self.superseded(id, file))
    }
    /// The rebuilt pages say which commit they hold, and they have to hold what the
    /// owner's database held at that commit, and be the commit the capturer said it
    /// copied. A capturer that skipped a frame, kept an old page version or copied an
    /// uncommitted one fails here.
    fn matches_owner(
        &mut self,
        slot: &Slot,
        txid: u64,
        seq: u64,
        state: &ActorState,
    ) -> Result<(), String> {
        let local = self.locals.get(slot).and_then(|l| l.get(&seq));
        if local != Some(&state.log) {
            self.reject(format!(
                "TXID {txid} rebuilds to {:?}, and its owner had {local:?} at commit {seq}",
                state.log
            ))?;
        }
        if self.opaque && !self.rows_unread.contains(&(slot.clone(), seq)) {
            let rows = self.rows_at.get(slot).and_then(|r| r.get(&seq));
            if rows != Some(&state.rows) {
                self.reject(format!(
                    "TXID {txid}'s rows hash to {:x}, and its owner's to {rows:x?} at commit {seq}",
                    state.rows
                ))?;
            }
        }
        let reported = self.reported.get(&(slot.clone(), txid)).copied();
        if reported != Some(seq) {
            self.reject(format!(
                "TXID {txid} holds commit {seq}, and its capturer reported {reported:?}"
            ))?;
        }
        Ok(())
    }
    fn superseded(&self, id: IoId, file: &FileKey) -> bool {
        self.claims.iter().any(|((owner, epoch), holder)| {
            *holder == id.process()
                && *epoch == file.epoch
                && owner.strip_suffix("/owner.json") == Some(file.actor_prefix.as_str())
                && self.latest_claim.get(owner).is_some_and(|l| l > epoch)
        })
    }
    pub(super) fn release(
        &mut self,
        a: &Activation,
        id: u64,
        check: RequestId,
        at: usize,
    ) -> Result<(), String> {
        let owner = Owner {
            holder: Some(a.holder),
            epoch: a.epoch,
        };
        let eligible = self
            .checks
            .get(&check)
            .is_some_and(|cert| cert.eligible.contains(&id) && cert.owner.as_ref() == Some(&owner));
        if !eligible {
            self.reject(format!(
                "reply {id} not eligible at the start of its passing check"
            ))?;
        }
        if self.opaque {
            let Some(reply) = self.opaque_replies.get_mut(&(a.holder, id)) else {
                return self.reject(format!("released {id}, which no handler left in the gate"));
            };
            let misdirected = reply.activation != *a || reply.released;
            reply.released = true;
            if misdirected {
                self.reject("misdirected or duplicate reply")?;
            }
            return Ok(());
        }
        let c = self.calls.get(&id).ok_or("unknown client reply")?;
        let (activation, view) = c.handled.as_ref().ok_or("reply before handling")?;
        let misdirected = activation != a || c.returned.is_some();
        let view = view.clone();
        let through = c.bound;
        if misdirected {
            self.reject("misdirected or duplicate reply")?;
        }
        if !self.released_view_stored(a, &view, through) {
            self.reject("reply not durable")?;
        }
        self.calls
            .get_mut(&id)
            .ok_or("unknown client reply")?
            .returned = Some(at);
        if !self.linearizable(&a.actor) {
            self.reject(format!("nonlinearizable history for {}", a.actor))?;
        }
        Ok(())
    }
    /// A reply's view must be in what its epoch's files rebuild to, through the file
    /// the reply was tied to. A reply tied to too early a file fails here even if a
    /// later file happens to have landed already.
    fn released_view_stored(&self, a: &Activation, view: &[u64], through: Option<u64>) -> bool {
        let Some(through) = through else {
            return false;
        };
        let Some(files) = self.files.get(&(actor_prefix(&a.actor), a.epoch)) else {
            return false;
        };
        let upto = files
            .range(..=through)
            .map(|(t, bytes)| (*t, bytes.clone()))
            .collect();
        rebuild_state(&upto)
            .ok()
            .flatten()
            .is_some_and(|state| state.log.starts_with(view))
    }
    /// Whether some serial execution of this actor explains every reply.
    ///
    /// Every write has one place, because the log orders them: the longest view any reply
    /// saw has to contain every other view as a prefix. That fixes each call's place
    /// in the serial order, so all that is left is real time: a call that returned before
    /// another was invoked must not be placed after it. A write nobody got a reply to
    /// may have taken effect if a reply saw it, and then needs no reply of its own.
    fn linearizable(&self, actor: &str) -> bool {
        let replies: Vec<(&Call, &[u64])> = self
            .calls
            .values()
            .filter(|c| c.actor == actor)
            .filter_map(|c| Some((c, c.reply()?)))
            .collect();
        let longest = replies
            .iter()
            .map(|(_, view)| *view)
            .max_by_key(|view| view.len())
            .unwrap_or(&[]);
        if replies.iter().any(|(_, view)| !longest.starts_with(view)) {
            return false;
        }
        let unique: BTreeSet<u64> = longest.iter().copied().collect();
        if unique.len() != longest.len() {
            return false;
        }
        // A write that makes the log n long goes to place 2n - 1, and a read that saw a
        // log n long goes to place 2n, between the writes around it.
        let mut placed: Vec<(usize, Option<usize>, usize)> = vec![];
        for (&id, c) in self.calls.iter().filter(|(_, c)| c.actor == actor) {
            let position = longest.iter().position(|x| *x == id);
            let place = match (c.write, c.reply(), position) {
                (true, Some(view), Some(at)) if view.len() == at + 1 => 2 * view.len() - 1,
                (true, None, Some(at)) => 2 * (at + 1) - 1,
                (false, Some(view), None) => 2 * view.len(),
                (_, None, None) => continue,
                _ => return false,
            };
            placed.push((c.invoked, c.returned, place));
        }
        if longest
            .iter()
            .any(|id| !self.calls.get(id).is_some_and(|c| c.actor == actor))
        {
            return false;
        }
        placed.sort_unstable();
        let mut returned: Vec<(usize, usize)> = placed
            .iter()
            .filter_map(|(_, at, place)| Some(((*at)?, *place)))
            .collect();
        returned.sort_unstable();
        let mut next = returned.iter().peekable();
        let mut latest = 0;
        for (invoked, _, place) in &placed {
            while let Some((_, earlier)) = next.next_if(|(at, _)| at < invoked) {
                latest = latest.max(*earlier);
            }
            if latest > *place {
                return false;
            }
        }
        true
    }
}

/// The newest epoch with a TXID 1, its unbroken run from TXID 1, and within that the
/// newest snapshot and everything after it.
fn choose_restore(keys: &[FileKey]) -> Option<Choice> {
    let mut epochs: BTreeMap<u64, BTreeMap<u64, bool>> = BTreeMap::new();
    for key in keys {
        epochs
            .entry(key.epoch)
            .or_default()
            .insert(key.txid, key.snapshot);
    }
    let (&epoch, files) = epochs.iter().rev().find(|(_, f)| f.contains_key(&1))?;
    let run: Vec<(u64, bool)> = (1..)
        .map_while(|txid| files.get(&txid).map(|s| (txid, *s)))
        .collect();
    let start = run.iter().rposition(|(_, snapshot)| *snapshot).unwrap_or(0);
    Some((epoch, run[start..].iter().map(|(txid, _)| *txid).collect()))
}
fn shape_of(a: &Activation, keys: &[FileKey], choice: Option<&Choice>) -> RestoreShape {
    let Some((epoch, txids)) = choice else {
        return RestoreShape::default();
    };
    let last = txids.last().copied().unwrap_or(0);
    RestoreShape {
        later_snapshot: txids.first().is_some_and(|t| *t > 1),
        gap: keys.iter().any(|k| k.epoch == *epoch && k.txid > last),
        skipped_empty_epoch: epoch + 1 < a.epoch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(epoch: u64, txid: u64, snapshot: bool) -> FileKey {
        FileKey {
            actor_prefix: "actors/a".into(),
            epoch,
            txid,
            snapshot,
        }
    }

    #[test]
    fn oracle_distinguishes_a_late_stale_read_from_an_overlapping_read() {
        let a = Activation {
            actor: "a".into(),
            holder: Process { node: 1, boot: 1 },
            epoch: 1,
        };
        let mut audit = Audit::default();
        audit.invoke(1, "a".into(), 1, true, 1).unwrap();
        let append = audit.calls.get_mut(&1).unwrap();
        append.handled = Some((a.clone(), vec![1]));
        append.returned = Some(3);
        audit.invoke(2, "a".into(), 2, false, 4).unwrap();
        let read = audit.calls.get_mut(&2).unwrap();
        read.handled = Some((a, vec![]));
        read.returned = Some(5);
        assert!(!audit.linearizable("a"));
        audit.calls.get_mut(&2).unwrap().invoked = 2;
        assert!(audit.linearizable("a"));
    }

    #[test]
    fn oracle_refuses_replies_that_disagree_on_the_order_of_writes() {
        let a = Activation {
            actor: "a".into(),
            holder: Process { node: 1, boot: 1 },
            epoch: 1,
        };
        let mut audit = Audit::default();
        for (id, view) in [(1, vec![1]), (2, vec![2])] {
            audit.invoke(1, "a".into(), id, true, 1).unwrap();
            let call = audit.calls.get_mut(&id).unwrap();
            call.handled = Some((a.clone(), view));
            call.returned = Some(3);
        }
        assert!(!audit.linearizable("a"));
    }

    #[test]
    fn oracle_accepts_a_write_seen_by_a_reply_without_a_reply_of_its_own() {
        let a = Activation {
            actor: "a".into(),
            holder: Process { node: 1, boot: 1 },
            epoch: 1,
        };
        let mut audit = Audit::default();
        audit.invoke(1, "a".into(), 1, true, 1).unwrap();
        audit.calls.get_mut(&1).unwrap().handled = Some((a.clone(), vec![1]));
        audit.invoke(1, "a".into(), 2, false, 2).unwrap();
        let read = audit.calls.get_mut(&2).unwrap();
        read.handled = Some((a, vec![1]));
        read.returned = Some(3);
        assert!(audit.linearizable("a"));
    }

    #[test]
    fn restore_choice_takes_the_newest_snapshot_in_the_unbroken_run() {
        let keys = [
            key(1, 1, true),
            key(1, 2, false),
            key(2, 1, true),
            key(2, 2, false),
            key(2, 3, true),
            key(2, 4, false),
            key(2, 6, false),
            key(3, 2, false),
        ];
        assert_eq!(choose_restore(&keys), Some((2, vec![3, 4])));
        assert_eq!(choose_restore(&[key(3, 2, false)]), None);
    }
}
