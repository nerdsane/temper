//! What holds after every step. [`Messaging::validate`] checks it, so a simulator can stop a run at
//! the first state that breaks a rule, before any audit sees the damage.
use super::{ArrivalStage, Conn, Messaging, Read, Send, Stage};
use std::collections::BTreeMap;
use temperd_execution::MessageId;

impl Messaging {
    /// Check the rules that hold after every [`Messaging::step`]. Reads only.
    ///
    /// # Errors
    /// The first rule the state breaks.
    pub fn validate(&self) -> Result<(), String> {
        if self.stopped && !self.sends.is_empty() {
            return Err(format!("stopped with {} sends", self.sends.len()));
        }
        if let Some(actor) = &self.tried_without_the_type {
            return Err(format!(
                "tried {actor} here, though this node can't run its type and nothing here named it"
            ));
        }
        if let Some(sequence) = self.sends.keys().find(|s| **s > self.next_sequence) {
            return Err(format!("send {sequence} is ahead of the send counter"));
        }
        for (actor, target) in &self.routes {
            if target.node().is_none_or(|n| n == self.process.node) {
                return Err(format!("the route for {actor} is {target:?}"));
            }
        }
        for (sequence, y) in &self.sends {
            self.validate_send(*sequence, y)
                .map_err(|e| format!("send {sequence} in {:?}: {e}", y.stage))?;
        }
        self.validate_peer_counts()?;
        self.validate_lookups()?;
        self.validate_leases()?;
        self.validate_arrivals()
    }

    fn validate_send(&self, sequence: u64, y: &Send) -> Result<(), String> {
        if y.target
            .as_ref()
            .is_some_and(|t| t.node() == Some(self.process.node))
        {
            return Err("the target is this node, as a peer".into());
        }
        if y.refusals >= self.config.refusal_limit {
            return Err(format!("{} refusals and still going", y.refusals));
        }
        if y.may_wait && y.refusals == 0 && !y.skipped_here {
            return Err("may wait with no refusal".into());
        }
        match &y.stage {
            Stage::Resolving => {
                let carried = self.lookups.get(&y.actor);
                if !carried.is_some_and(|l| l.sends.contains(&sequence)) {
                    return Err("no lookup carries it".into());
                }
            }
            Stage::Opening { peer } => {
                if !matches!(self.conns.get(peer), Some(Conn::Opening { .. })) {
                    return Err(format!("{:?} for this peer", self.conns.get(peer)));
                }
            }
            Stage::Waiting { target } => {
                if y.attempts == 0 {
                    return Err("waits with no attempt out".into());
                }
                if y.target.as_ref() != Some(target) {
                    return Err(format!("the target is {:?}", y.target));
                }
                if let Some(node) = target.node()
                    && self.conns.get(&node) != Some(&Conn::Open)
                {
                    return Err(format!("{:?} for this peer", self.conns.get(&node)));
                }
            }
            Stage::Backoff { until_ms } => match y.budget_until_ms {
                Some(budget) if *until_ms <= budget => {}
                budget => return Err(format!("the budget ends at {budget:?}")),
            },
            Stage::Placing { .. } => {
                if y.refusals == 0 && !y.skipped_here {
                    return Err("picks a node with no refusal".into());
                }
                if !self.leases_reading {
                    return Err("nothing reads the leases for it".into());
                }
            }
        }
        Ok(())
    }

    fn validate_peer_counts(&self) -> Result<(), String> {
        let mut counted = BTreeMap::new();
        for peer in self.sends.values().filter_map(|y| y.stage.peer()) {
            *counted.entry(peer).or_insert(0_usize) += 1;
        }
        if counted != self.peer_waiting {
            return Err(format!(
                "sends wait on {counted:?}, and the counts say {:?}",
                self.peer_waiting
            ));
        }
        Ok(())
    }

    fn validate_lookups(&self) -> Result<(), String> {
        let mut reading: BTreeMap<&str, usize> = BTreeMap::new();
        for (id, (_, read)) in &self.reads {
            if id.process != self.process || id.sequence > self.next_read {
                return Err(format!("read {id:?} was not sent by this core"));
            }
            if let Read::Owner { actor } | Read::Lease { actor, .. } = read {
                *reading.entry(actor).or_insert(0) += 1;
            }
        }
        for (actor, lookup) in &self.lookups {
            if reading.remove(actor.as_str()) != Some(1) {
                return Err(format!("the lookup for {actor} has no one read out"));
            }
            for sequence in &lookup.sends {
                // A send can end while its lookup is out, and then the lookup finds nothing.
                if let Some(y) = self.sends.get(sequence)
                    && y.stage != Stage::Resolving
                {
                    return Err(format!("{actor}'s lookup carries send {sequence}"));
                }
            }
        }
        if let Some(actor) = reading.keys().next() {
            return Err(format!("a read for {actor} with no lookup"));
        }
        Ok(())
    }

    fn validate_leases(&self) -> Result<(), String> {
        let out = self
            .reads
            .values()
            .filter(|(_, r)| matches!(r, Read::LeaseList | Read::LeaseRecord))
            .count();
        if out != self.leases_pending.len() || self.leases_reading != (out > 0) {
            return Err(format!(
                "{out} lease reads out, {} pending, reading is {}",
                self.leases_pending.len(),
                self.leases_reading
            ));
        }
        Ok(())
    }

    /// Each message this core holds waits on exactly one thing.
    fn validate_arrivals(&self) -> Result<(), String> {
        let mut places: BTreeMap<MessageId, usize> = BTreeMap::new();
        let lookups = self.lookups.values().flat_map(|l| l.arrivals.iter());
        let asking = self.asking.values().flatten().map(|(id, _)| id);
        let giving = self
            .giving
            .values()
            .flat_map(|g| std::iter::once(&g.first).chain(&g.later));
        for id in lookups.chain(asking).chain(giving) {
            *places.entry(*id).or_insert(0) += 1;
        }
        let mut held = 0;
        for (id, a) in &self.arrivals {
            let place = places.remove(id).unwrap_or(0);
            match a.stage {
                ArrivalStage::Held if place == 1 => held += 1,
                ArrivalStage::WithExecution if place == 0 => {}
                stage => return Err(format!("message {id} is {stage:?} in {place} places")),
            }
        }
        if let Some(id) = places.keys().next() {
            return Err(format!("message {id} is waiting but has no arrival"));
        }
        if held != self.held {
            return Err(format!(
                "{held} messages held, and the count says {}",
                self.held
            ));
        }
        self.validate_wakes()?;
        for (actor, giving) in &self.giving {
            let first = self.arrivals.get(&giving.first).map(|a| a.actor.as_str());
            if first != Some(actor.as_str()) {
                return Err(format!("giving up {actor} for a message to {first:?}"));
            }
        }
        Ok(())
    }

    /// A wake with Execution is in the list for its actor, once, and nothing else is there.
    fn validate_wakes(&self) -> Result<(), String> {
        let mut listed = 0;
        for (actor, ids) in &self.wakes {
            for id in ids {
                let a = self.arrivals.get(id);
                let good = a.is_some_and(|a| {
                    a.wake && a.actor == *actor && a.stage == ArrivalStage::WithExecution
                });
                if !good {
                    return Err(format!("wake {id} for {actor} is {a:?}"));
                }
                listed += 1;
            }
        }
        let with_execution = self
            .arrivals
            .values()
            .filter(|a| a.wake && a.stage == ArrivalStage::WithExecution)
            .count();
        if with_execution != listed {
            return Err(format!(
                "{with_execution} wakes with Execution, and {listed} listed"
            ));
        }
        Ok(())
    }
}
