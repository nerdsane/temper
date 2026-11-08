//! What holds after every step. [`Storage::validate`] checks it, so a simulator can stop a
//! run at the first state that breaks a rule, before any audit sees the damage.
use super::{Actor, Sending, Stage, Storage};
use std::collections::BTreeMap;
use temperd_ownership::{Activation, Process, RequestId};

impl Storage {
    /// Check the rules that hold after every [`Storage::step`]. Reads only.
    ///
    /// # Errors
    /// The first rule the state breaks.
    pub fn validate(&self) -> Result<(), String> {
        for (id, (_, a, sending)) in &self.pending {
            if id.process != self.process || id.sequence > self.next {
                return Err(format!("request {id:?} was not sent by this process"));
            }
            if self.held(a).is_none() {
                return Err(format!(
                    "request {id:?} ({sending:?}) for {a:?}, which is not held"
                ));
            }
        }
        for (name, s) in &self.actors {
            validate_actor(self.process, name, s, &self.pending)?;
        }
        Ok(())
    }
}

fn validate_actor(
    process: Process,
    name: &str,
    s: &Actor,
    pending: &BTreeMap<RequestId, (u64, Activation, Sending)>,
) -> Result<(), String> {
    let fail = |what: &str| Err(format!("{name} at epoch {}: {what}", s.activation.epoch));
    if s.activation.actor != name || s.activation.holder != process {
        return fail("the activation names another actor or process");
    }
    let requests = pending
        .values()
        .filter(|(_, a, sending)| *a == s.activation && !matches!(sending, Sending::Delete))
        .count();
    if requests > 1 {
        return fail("more than one request in flight");
    }
    if s.in_flight != (requests == 1) {
        return fail("in_flight disagrees with the requests pending");
    }
    if s.in_flight && s.backoff.is_some() {
        return fail("a retry waits while a request is in flight");
    }
    if !matches!(s.stage, Stage::Active) {
        let empty = s.files.is_empty()
            && s.unbound.is_empty()
            && s.built_txid == 0
            && s.durable_txid == 0
            && !s.closing
            && !s.final_stored;
        return if empty {
            Ok(())
        } else {
            fail("files, replies or closing before the database is installed")
        };
    }
    if s.built_txid == 0 {
        return fail("active with no TXID 1");
    }
    if s.durable_txid > s.built_txid {
        return fail("durable past the newest file built");
    }
    if s.durable_seq.unwrap_or(0) > s.built_seq || s.built_seq > s.committed_seq {
        return fail("durable, built and committed commits out of order");
    }
    let mut expect = s.files.front().map(|f| f.txid);
    for f in &s.files {
        if Some(f.txid) != expect {
            return fail("unconfirmed files are not consecutive");
        }
        if f.txid <= s.durable_txid {
            return fail("an unconfirmed file at or below the durable TXID");
        }
        if s.covers.get(&f.txid) != Some(&f.seq) {
            return fail("an unconfirmed file is missing from covers");
        }
        expect = f.txid.checked_add(1);
    }
    if s.files.back().is_some_and(|f| f.txid != s.built_txid) {
        return fail("the newest unconfirmed file is not the newest built");
    }
    // `bind` runs whenever a file or a reply arrives, so nothing left unbound is covered.
    let covered = s.covers.values().max().copied();
    if let (Some(&(reply, seq)), Some(covered)) = (s.unbound.front(), covered)
        && seq <= covered
    {
        return fail(&format!(
            "reply {reply} waits although a file covers commit {seq}"
        ));
    }
    if s.final_stored && !(s.closing && s.files.is_empty()) {
        return fail("final snapshot stored with files left or without closing");
    }
    Ok(())
}
