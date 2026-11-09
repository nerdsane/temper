//! covers = ["S-LOG-06"]
//! route = "dst"
//! fact = "the scenarios must give the same answers under each condition"
//!
//! The same query, the same answer: writes go one at a time, each sent again until a caller has it
//! answered, and then a read. Whatever the seed's condition did on the way, the read's answer must be
//! exactly those writes, in order, as with no fault at all. Four hand-written stores once gave four
//! answers to one query, and a store that loses or invents a row fails here.
use super::kit::{Condition, run_until, start, verdict};
use crate::Ending;
use crate::sample::{Sample, request, request_id};
use temper_sim::{Event, Failure, Request, Scenario, Schedule, Sim, World};

const ACTOR: &str = "same-answers";
const WRITES_A_ROUND: u64 = 16;
const ROUNDS: u64 = 16;

#[derive(Default)]
struct OneAtATime {
    waiting: bool,
    writes_wanted: u64,
    /// How many writes have been answered, and so how many a read must show.
    written: u64,
    read_id: u64,
    /// The last read's answer, for the writes it must show.
    answer: Option<(u64, Vec<u8>)>,
}
impl Scenario for OneAtATime {
    fn next_request(&mut self, _: &mut Schedule) -> Option<Request> {
        if self.waiting || self.answer_is_current() {
            return None;
        }
        self.waiting = true;
        let body = if self.written < self.writes_wanted {
            request("add", self.written + 1)
        } else {
            self.read_id += 1;
            request("read", self.read_id)
        };
        Some(Request {
            actor: ACTOR.to_owned(),
            body,
        })
    }
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { body, reply, .. } => {
                self.waiting = false;
                if body.starts_with(b"add") && request_id(body) == Some(self.written + 1) {
                    self.written += 1;
                }
                if body.starts_with(b"read") {
                    self.answer = Some((self.written, reply.clone()));
                }
            }
            Event::NotAnswered { .. } => self.waiting = false,
            _ => {}
        }
        Ok(())
    }
}
impl OneAtATime {
    fn answer_is_current(&self) -> bool {
        self.written == self.writes_wanted && self.answer.as_ref().is_some_and(|(at, _)| *at == self.written)
    }
}

fn script(sim: &mut Sim<Sample>, condition: Condition, checks: &mut OneAtATime) -> Result<Result<(), String>, Failure> {
    for round in 1..=ROUNDS {
        checks.writes_wanted = round * WRITES_A_ROUND;
        run_until(sim, checks, |checks, _| checks.answer_is_current())?;
        if !checks.answer_is_current() {
            return Ok(Err(format!(
                "round {round} never got a read answered after {} writes: {} written",
                checks.writes_wanted, checks.written
            )));
        }
        let wanted: Vec<String> = (1..=checks.written).map(|id| id.to_string()).collect();
        let wanted = wanted.join(" ");
        let got = checks
            .answer
            .as_ref()
            .map(|(_, reply)| String::from_utf8_lossy(reply).into_owned());
        if got.as_deref() != Some(wanted.as_str()) {
            return Ok(Err(format!("a read answered {got:?}, not {wanted:?}")));
        }
        if condition.met(&sim.world()).is_ok() {
            break;
        }
    }
    Ok(Ok(()))
}

pub fn run(seed: u64) -> Ending {
    let condition = Condition::of_seed(seed);
    let mut checks = OneAtATime::default();
    let mut sim = start::<Sample>(seed, condition, condition.options(10_000));
    let (failure, fact) = match script(&mut sim, condition, &mut checks) {
        Ok(fact) => (None, fact),
        Err(failure) => (Some(failure), Ok(())),
    };
    verdict(&sim, condition, failure, fact)
}
