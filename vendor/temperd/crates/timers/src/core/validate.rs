//! What holds after every step of the timers core. A simulator calls this after each step and
//! ends the run at the first rule that breaks.
use super::{Pending, Timers};
use std::collections::BTreeMap;

impl Timers {
    /// Check the core's own rules. This only reads.
    ///
    /// # Errors
    /// The first rule that does not hold.
    pub fn validate(&self) -> Result<(), String> {
        if !self.out.is_empty() {
            return Err("effects left behind after a step".into());
        }
        if !self.live {
            return self.validate_stopped();
        }
        if self.config.elect != self.elect_at.is_some() {
            return Err(format!(
                "elect is {}, with next read {:?}",
                self.config.elect, self.elect_at
            ));
        }
        if !self.config.elect && self.scanner_until.is_some() {
            return Err("a scanner on a node outside the election".into());
        }
        self.validate_requests()?;
        self.validate_actors()?;
        self.validate_scan()
    }

    fn validate_stopped(&self) -> Result<(), String> {
        if !self.actors.is_empty()
            || !self.waiting_wakes.is_empty()
            || !self.pending.is_empty()
            || !self.resends.is_empty()
            || !self.rewakes.is_empty()
        {
            return Err("a stopped process still holds work".into());
        }
        if self.scanner_until.is_some()
            || self.elect_at.is_some()
            || self.electing
            || self.scan.listing
        {
            return Err("a stopped process still scans or takes part in the election".into());
        }
        Ok(())
    }

    fn validate_requests(&self) -> Result<(), String> {
        let mut reads = 0;
        let mut writes = 0;
        let mut lists = 0;
        for (id, (_, pending)) in &self.pending {
            if id.process != self.process || id.sequence > self.next_request {
                return Err(format!("request {id:?} is not this process's"));
            }
            match pending {
                Pending::ScannerRead => reads += 1,
                Pending::ScannerWrite(record) => {
                    writes += 1;
                    if record.holder != self.process {
                        return Err("a scanner write naming another process".into());
                    }
                }
                Pending::List => lists += 1,
                Pending::Entry(_) | Pending::Delete | Pending::Named(_) => {}
            }
        }
        if reads != usize::from(self.electing) {
            return Err(format!(
                "{reads} scanner reads, with electing {}",
                self.electing
            ));
        }
        if writes > 1 {
            return Err(format!("{writes} scanner writes at once"));
        }
        if lists != usize::from(self.scan.listing) {
            return Err(format!(
                "{lists} listings, with listing {}",
                self.scan.listing
            ));
        }
        Ok(())
    }

    fn validate_actors(&self) -> Result<(), String> {
        let mut puts = BTreeMap::<&str, u32>::new();
        let held = self.pending.values().filter_map(|(_, p)| match p {
            Pending::Entry(put) => Some(put),
            _ => None,
        });
        for put in held.chain(self.resends.iter().map(|(_, put)| put)) {
            *puts.entry(put.actor.as_str()).or_default() += 1;
            let Some(a) = self.actors.get(&put.actor) else {
                return Err(format!(
                    "an entry PUT for {}, which is not loaded",
                    put.actor
                ));
            };
            if a.open
                .as_ref()
                .is_none_or(|(work, key)| *work != put.work || *key != put.key)
            {
                return Err(format!(
                    "an entry PUT for {} that no open run holds: {} of run {}, open {:?}",
                    put.actor, put.key, put.work, a.open
                ));
            }
        }
        if let Some((actor, count)) = puts.iter().find(|(_, count)| **count > 1) {
            return Err(format!("{count} entry PUTs out for {actor}"));
        }
        for (actor, a) in &self.actors {
            if a.activation.actor != *actor || a.activation.holder != self.process {
                return Err(format!("{actor} holds activation {:?}", a.activation));
            }
            if a.next_sequence == 0 {
                return Err(format!("{actor}'s sequence is zero"));
            }
            if let Some(current) = &a.current
                && current.actor != *actor
            {
                return Err(format!("{actor}'s current entry names {}", current.actor));
            }
            if let Some((_, key)) = &a.open {
                let Some(name) = crate::names::parse_entry_key_of(key, actor) else {
                    return Err(format!("{actor} holds an entry that does not parse: {key}"));
                };
                if name.actor != *actor
                    || name.epoch != a.activation.epoch
                    || name.sequence >= a.next_sequence
                {
                    return Err(format!(
                        "{actor} at epoch {} holds {key}",
                        a.activation.epoch
                    ));
                }
            }
            if self.waiting_wakes.contains_key(actor) {
                return Err(format!(
                    "a wake waits for a load of {actor}, which is loaded"
                ));
            }
        }
        Ok(())
    }

    fn validate_scan(&self) -> Result<(), String> {
        if self.scan.sent > self.config.wake_limit {
            return Err(format!("{} first wakes in one scan", self.scan.sent));
        }
        for (key, r) in &self.rewakes {
            if r.wait < self.config.rewake_ms || r.wait > self.config.rewake_cap_ms {
                return Err(format!("{key} backs off by {} ms", r.wait));
            }
        }
        if let Some((actor, wakes)) = self
            .waiting_wakes
            .iter()
            .find(|(_, wakes)| wakes.is_empty())
        {
            return Err(format!("{actor} waits for {} wakes", wakes.len()));
        }
        Ok(())
    }
}
