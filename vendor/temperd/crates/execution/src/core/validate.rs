//! What holds after every step. [`Execution::validate`] checks it, so a simulator can stop
//! a run at the first state that breaks a rule, before any audit sees the damage.
use super::{Execution, Line, Slot, Stage};
use std::collections::BTreeSet;

impl Execution {
    /// Check the rules that hold after every [`Execution::step`]. Reads only.
    ///
    /// # Errors
    /// The first rule the state breaks.
    pub fn validate(&self) -> Result<(), String> {
        if self.shutting_down && self.admitting {
            return Err("admitting while shutting down".into());
        }
        let waiting = self
            .actors
            .values()
            .filter(|s| s.room_since_ms.is_some())
            .count();
        if waiting != self.room_waiting {
            return Err(format!(
                "{waiting} actors wait for room, and the count says {}",
                self.room_waiting
            ));
        }
        let mut queued = BTreeSet::new();
        for (line, actors) in Line::ALL.into_iter().zip(&self.lines) {
            for actor in actors {
                if !queued.insert(actor.as_str()) {
                    return Err(format!("{actor} is queued twice"));
                }
                let Some(s) = self.actors.get(actor).filter(|s| s.queued == Some(line)) else {
                    return Err(format!("{actor} is in the {line:?} line but not marked so"));
                };
                // A refused message can leave a load in an earlier line than its mailbox asks for, until the line
                // reaches it; a message never leaves its load waiting in a later one.
                let asks = Line::of(&s.mailbox);
                if asks < line {
                    return Err(format!(
                        "{actor} waits in the {line:?} line, and its mailbox asks for {asks:?}"
                    ));
                }
            }
        }
        if let Some(work) = self.owners.keys().find(|w| **w >= self.next_work) {
            return Err(format!("work {work} is ahead of the work counter"));
        }
        for (actor, s) in &self.actors {
            if s.queued.is_some() && !queued.contains(actor.as_str()) {
                return Err(format!("{actor} is marked queued but not in the queue"));
            }
            self.validate_slot(actor, s)
                .map_err(|e| format!("{actor} in {:?}: {e}", s.stage))?;
        }
        Ok(())
    }

    fn validate_slot(&self, actor: &str, s: &Slot) -> Result<(), String> {
        if s.room_since_ms.is_some() && s.queued.is_none() {
            return Err("waits for room without being queued".into());
        }
        if s.queued.is_some() && s.stage != Stage::Waiting {
            return Err("queued after its load began".into());
        }
        let unloaded = matches!(s.stage, Stage::Waiting | Stage::Claiming);
        if unloaded == s.activation.is_some() {
            return Err(format!("activation {:?}", s.activation));
        }
        if unloaded && (s.run.is_some() || s.building.is_some() || !s.tickets.is_empty()) {
            return Err("a handler, a hook or a held reply with no activation".into());
        }
        if s.run.is_some() && s.stage != Stage::Ready {
            return Err("a handler runs outside Ready".into());
        }
        if s.building.is_some() && !matches!(s.stage, Stage::Building | Stage::Rebuilding) {
            return Err("a hook runs outside a build".into());
        }
        if (s.hook_failed || s.close_sent) && s.stage != Stage::Closing {
            return Err("a failed hook or a sent close outside Closing".into());
        }
        if let Some(ticket) = s.tickets.keys().find(|t| **t >= self.next_ticket) {
            return Err(format!("ticket {ticket} is ahead of the ticket counter"));
        }
        let works = s
            .in_flight
            .iter()
            .map(|(w, _)| *w)
            .chain(s.run.as_ref().map(|r| r.work))
            .chain(s.building.map(|(w, _)| w));
        for work in works {
            if self.owners.get(&work).map(String::as_str) != Some(actor) {
                return Err(format!(
                    "work {work} belongs to {:?}",
                    self.owners.get(&work)
                ));
            }
        }
        Ok(())
    }
}
