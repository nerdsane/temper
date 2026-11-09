//! covers = ["S-READ-01"]
//! route = "dst"
//!
//! Every read of a record hears exactly what the policy's read statements let that caller have, or a refusal that names
//! no position, on the real machine under the real door, on every node, whatever the faults do. A guard that follows a
//! reference its caller sets to another record of its actor is decided for that caller, before it runs: one who may
//! not read that record hears the policy's refusal and not the guard's sentence, and no reply holds that record's value.
//! The machine is the one every node runs, over the app as admission stores it, and who is in which group is what the
//! app's owner gave on its control actor's log, which each node hears and decides under.
use std::collections::BTreeSet;

use temper_ir::values::Value;
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_kernel::outcome::{FailureCode, ReadOutcome, ReadRequest};
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, World};

use super::orders_under_a_door::{
    ADD_LINE, ANN, AUDITOR, CLERK, LINE, Node, ORDER, PEEK, PRICE, SECRET, STATUS, STRANGER, THE_LINE, THE_ORDER,
    THE_PRICE, THE_TITLE, TITLE, add_the_line, name, open_the_order, peek, read, serving, the_order,
    the_owner_gives_its_grants,
};
use crate::Ending;
use crate::grants::asked_until_answered;

const WHO: [&str; 4] = [ANN, CLERK, AUDITOR, STRANGER];

/// How a read of this record by this caller must end: the fields it hears, or a refusal.
fn hears(who: &str, of: &str) -> Option<BTreeSet<&'static str>> {
    match (who, of) {
        (ANN, ORDER) => Some(
            [
                STATUS,
                super::orders_under_a_door::OWNER,
                TITLE,
                SECRET,
                "created",
                "updated",
            ]
            .into(),
        ),
        (CLERK, ORDER) => Some([TITLE].into()),
        (AUDITOR, LINE) => Some([STATUS, PRICE, "created", "updated"].into()),
        _ => None,
    }
}

#[derive(Default)]
struct Door {
    keys: u64,
    /// How many answers were judged.
    reads: u64,
    peeks: u64,
    /// The last call's answer is in.
    answered: bool,
}

impl Door {
    fn judge_read(&mut self, asked: &ReadRequest, event: &Event) -> Result<(), String> {
        let who = asked.principal.id().as_str();
        let of = asked.record.as_str();
        let said = format!("{who}'s read of a {of}");
        let outcome = event.read_outcome().ok_or_else(|| format!("{said} ended in nothing"))?;
        let must = hears(who, of);
        match (&outcome, &must) {
            (ReadOutcome::Found { fields, reflects }, Some(must)) => {
                let heard: BTreeSet<&str> = fields.keys().map(|field| field.as_str()).collect();
                if heard != *must {
                    return Err(format!("{said} heard the fields {heard:?}, and may hear {must:?}"));
                }
                if reflects.position.is_none() {
                    return Err(format!("{said} found a record at no position"));
                }
                if who == CLERK && fields.get(&name(TITLE)) != Some(&Value::Text(THE_TITLE.into())) {
                    return Err(format!("{said} heard another title: {fields:?}"));
                }
            }
            (
                ReadOutcome::Failed {
                    code: FailureCode::ReadRefused,
                    reflects,
                },
                None,
            ) => {
                if reflects.position.is_some() {
                    return Err(format!(
                        "{said} was refused and told how far the log has come: {reflects:?}"
                    ));
                }
            }
            (other, _) => return Err(format!("{said} heard {other:?}, and must hear {must:?}")),
        }
        self.reads += 1;
        Ok(())
    }

    fn judge_peek(&mut self, asked: &MoveRequest, reply: &[u8]) -> Result<(), String> {
        let who = asked.principal.id().as_str();
        let said = format!("{who}'s peek at a line");
        if reply
            .windows(THE_PRICE.len())
            .any(|bytes| bytes == THE_PRICE.as_bytes())
        {
            return Err(format!("{said} was told the line's price"));
        }
        let heard = MoveReply::from_bytes(reply).map_err(|why| format!("{said}: {why:?}"))?;
        let as_it_must = match &heard {
            MoveReply::Refused {
                reason: RefusedFor::Guard { .. },
            } => who == AUDITOR,
            MoveReply::Refused {
                reason: RefusedFor::PolicyRefused,
            } => who != AUDITOR,
            _ => false,
        };
        if !as_it_must {
            return Err(format!("{said} heard {heard:?}"));
        }
        self.peeks += 1;
        Ok(())
    }
}

impl Scenario for Door {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        let who = WHO[rng.choose(WHO.len())];
        self.keys += 1;
        let body = match rng.choose(3) {
            0 => read(who, ORDER, THE_ORDER),
            1 => read(who, LINE, THE_LINE),
            _ => peek(who, self.keys),
        };
        Some(Request {
            actor: the_order(),
            body,
        })
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        let (Event::Answered { body, .. } | Event::NotAnswered { body, .. }) = event else {
            return Ok(());
        };
        self.answered = true;
        // Not being answered says nothing of the door.
        let Event::Answered { reply, .. } = event else {
            return Ok(());
        };
        if let Ok(asked) = ReadRequest::from_bytes(body) {
            return self.judge_read(&asked, event);
        }
        match MoveRequest::from_bytes(body) {
            Ok(asked) if asked.action == name(PEEK) => self.judge_peek(&asked, reply),
            Ok(asked) if asked.action == name(ADD_LINE) => Ok(()),
            _ => Ok(()),
        }
    }
}

/// One call through a node's door, with no fault drawn, asked again with time passing until it is answered: a node
/// decides nothing of this app until it has heard what its control actor's log holds of its grants.
fn asked(sim: &mut Sim<Node>, door: &mut Door, body: &[u8]) -> Result<(), Failure> {
    door.answered = false;
    asked_until_answered(sim, door, &the_order(), body)
}

fn script(sim: &mut Sim<Node>, door: &mut Door, seed: u64) -> Result<(), Failure> {
    the_owner_gives_its_grants(sim, door, seed)?;
    asked(sim, door, &open_the_order())?;
    asked(sim, door, &add_the_line())?;
    for who in WHO {
        asked(sim, door, &read(who, ORDER, THE_ORDER))?;
        asked(sim, door, &read(who, LINE, THE_LINE))?;
        door.keys += 1;
        asked(sim, door, &peek(who, door.keys))?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let mut door = Door::default();
    let mut sim = match Sim::<Node>::start(seed, serving(Options::default()), &mut door) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let went = script(&mut sim, &mut door, seed).and_then(|()| {
        let (reads, peeks) = (door.reads, door.peeks);
        if reads < 8 || peeks < 4 {
            return Err(Failure {
                seed,
                transition: sim.world().transition(),
                message: format!("with no fault drawn, only {reads} reads and {peeks} peeks were answered"),
                trace: sim.trace_hash(),
            });
        }
        sim.run(&mut door)
    });
    match went {
        Ok(()) => Ending::passed(sim.trace_hash()),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}
