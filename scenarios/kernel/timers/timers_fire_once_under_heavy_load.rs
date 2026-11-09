//! covers = ["S-WORK-02", "S-WORK-03"]
//! route = "dst"
//!
//! Many clients over many tickets, on the real machine, keep arming and cancelling timers through the seed's faults,
//! recovery included, each asking again under the same key when an answer is lost, and an idle ticket unloads while
//! its timer waits. Every kind of fault a run takes stays on, at its usual weight: only more of the work comes
//! between two of them. On every transition, inside each node, every commit a caller was told of is still where it
//! was told, and no arming in any log has fired twice or before it was due. When the faults end and enough time has
//! passed with nothing asking, no log holds an arming still live.
//!
//! The floor is at the bottom. A run that answers too few, crashes too few nodes in recovery or fires too few timers
//! tested less than this says, and so fails.
use super::tickets::{Arming, Tickets, live_armings, move_of};
use crate::Ending;
use crate::heavy::{Promises, RunShape, Shown, View, ViewRule, floor, look};
use std::collections::BTreeMap;
use temper_ir::values::Name;
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_sim::clients::{Asks, Clients, Shape};
use temper_sim::{Failure, Options, Request, Schedule, Sim};

const SLOTS: usize = 8;
const CLIENTS: usize = 16;
const STEPS: usize = 24_000;
/// How many ordinary moves come between two draws for a fault, as in the orders' heavy scenario.
const WORK_BETWEEN_FAULTS: usize = 7;
/// How many asks are made once more when the faults have ended.
const ASKS_AGAIN: usize = 64;
/// How long a ticket stays loaded with nothing to do: past the gaps between asks of it, and well short of its timers.
const IDLE_MS: u64 = 8_000;
/// Long past any due time here, through several scans, with nothing asking.
const WATCHED_MS: u64 = 300_000;

/// What a look must reach per run: past a run at the low end of two hundred seeds, and short of the worst three
/// together, so that a seed below it takes another seed and a real fall fails.
const ANSWERED: u64 = 320;
const RECEIPTS: u64 = 160;
const KILLED_IN_RECOVERY: u64 = 11;
const FIRES: u64 = 47;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Absent,
    Held,
    Released,
}

/// One ticket after another in each slot: once a ticket has expired, its slot takes up a new one.
#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u64,
    status: Status,
    /// The last answer said it was not in the status this client thought.
    in_doubt: bool,
}

#[derive(Debug)]
struct TicketMoves {
    slots: [Slot; SLOTS],
}

fn ticket(slot: usize, generation: u64) -> String {
    format!("load-{slot}-{generation}")
}

impl Asks for TicketMoves {
    fn next(&mut self, _client: usize, key: &str, rng: &mut Schedule) -> Option<Request> {
        let at = rng.choose(SLOTS);
        let some: &[&str] = match self.slots[at].status {
            Status::Absent => &["Hold"],
            Status::Held => &["Note", "Remind", "Remind", "Quiet", "Release"],
            Status::Released => &["Note", "Rehold", "Rehold"],
        };
        let ticket = ticket(at, self.slots[at].generation);
        Some(Request {
            body: move_of(some[rng.choose(some.len())], &ticket, key),
            actor: ticket,
        })
    }
    fn settled(&mut self, _client: usize, asked: &Request, reply: &[u8]) {
        let (Ok(reply), Ok(request)) = (MoveReply::from_bytes(reply), MoveRequest::from_bytes(&asked.body)) else {
            return;
        };
        let at = (0..SLOTS).find(|at| ticket(*at, self.slots[*at].generation) == asked.actor);
        let Some(slot) = at.map(|at| &mut self.slots[at]) else {
            return;
        };
        match (reply, request.action.as_str()) {
            // Only an expired ticket is in neither status it might be thought to be in, so a second wrong guess ends it.
            (
                MoveReply::Refused {
                    reason: RefusedFor::WrongStatus,
                },
                _,
            ) if slot.in_doubt => {
                slot.generation += 1;
                slot.status = Status::Absent;
                slot.in_doubt = false;
            }
            (
                MoveReply::Refused {
                    reason: RefusedFor::WrongStatus,
                },
                _,
            ) => {
                slot.in_doubt = true;
                slot.status = match slot.status {
                    Status::Held => Status::Released,
                    Status::Released | Status::Absent => Status::Held,
                };
            }
            (
                MoveReply::Refused {
                    reason: RefusedFor::RecordExists,
                },
                _,
            ) => slot.status = Status::Held,
            (MoveReply::Applied { .. } | MoveReply::Replayed { .. }, action) => {
                slot.in_doubt = false;
                match action {
                    "Hold" | "Rehold" => slot.status = Status::Held,
                    "Release" => slot.status = Status::Released,
                    _ => {}
                }
            }
            (MoveReply::Refused { .. }, _) => {}
        }
    }
}

/// What the freshest view of each ticket leaves live: of the newest holder, and of its longest log.
#[derive(Debug, Default)]
struct LastLogs {
    logs: BTreeMap<String, (u64, usize, BTreeMap<Name, Arming>)>,
}
impl ViewRule for LastLogs {
    fn view(&mut self, view: &View<'_>) -> Result<(), String> {
        let last = self.logs.get(view.actor);
        let fresher = last.is_none_or(|(epoch, len, _)| (view.epoch, view.commits.len()) >= (*epoch, *len));
        if fresher {
            let live = live_armings(view.commits);
            self.logs
                .insert(view.actor.to_owned(), (view.epoch, view.commits.len(), live));
        }
        Ok(())
    }
}

fn load() -> (RunShape, TicketMoves) {
    let run = RunShape {
        options: Options {
            steps: STEPS,
            work_between_faults: WORK_BETWEEN_FAULTS,
            idle_ms: IDLE_MS,
            ..Options::default()
        },
        clients: Shape {
            clients: CLIENTS,
            asks: u64::MAX,
            patience_ms: 5_000,
            first_wait_ms: 50,
            most_wait_ms: 2_000,
        },
        asks_again: ASKS_AGAIN,
    };
    let moves = TicketMoves {
        slots: [Slot {
            generation: 0,
            status: Status::Absent,
            in_doubt: false,
        }; SLOTS],
    };
    (run, moves)
}

type Checks = Clients<TicketMoves, Promises<LastLogs>>;

/// Time passes with nothing asking, then each ticket is asked once so that its holder shows its log. None holds an
/// arming still live, since every one has long been due.
fn every_arming_ended(seed: u64, sim: &mut Sim<Tickets>, clients: &mut Checks) -> Result<(), Failure> {
    let until_ms = sim.world().elapsed_ms() + WATCHED_MS;
    clients.checks.run_until(until_ms);
    clients.go_on();
    sim.run(clients)?;
    clients.checks.run_on();
    // A view of a tail no one was answered for can hold what the holder after it never saw, so only the holder
    // serving now can say what a ticket still holds. Those whose timers fired in plain sight have said.
    let rule = &clients.checks.rule;
    let tickets: Vec<String> = rule
        .logs
        .iter()
        .filter(|(_, (_, _, live))| !live.is_empty())
        .map(|(one, _)| one.clone())
        .collect();
    let looks = tickets.iter().map(|one| Request {
        actor: one.clone(),
        body: move_of("Note", one, &format!("the-last-look-at-{one}")),
    });
    clients.ask_again(looks.collect::<Vec<_>>());
    clients.finish();
    sim.run(clients)?;
    for (ticket, (_, _, live)) in &clients.checks.rule.logs {
        if !live.is_empty() {
            return Err(Failure {
                seed,
                transition: sim.world().transition(),
                message: format!(
                    "{ticket} still holds {live:?} live {} ms in, {WATCHED_MS} ms after the clients stopped asking",
                    sim.world().elapsed_ms()
                ),
                trace: sim.trace_hash(),
            });
        }
    }
    Ok(())
}

fn enough(shown: &Shown) -> Result<(), String> {
    floor("callers were answered", shown.answered, shown.runs, ANSWERED)?;
    floor("a caller was told of a commit", shown.receipts, shown.runs, RECEIPTS)?;
    floor(
        "a node died in its own recovery",
        shown.killed_in_recovery,
        shown.runs,
        KILLED_IN_RECOVERY,
    )?;
    floor("a timer fired", shown.fires, shown.runs, FIRES)
}

pub fn run(seed: u64) -> Ending {
    look::<Tickets, _, LastLogs>(seed, load, every_arming_ended, enough)
}
