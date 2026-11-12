//! covers = ["S-WORK-02", "S-WORK-03"]
//! route = "dst"
//!
//! Many clients over many tickets, on the real machine, keep arming and cancelling timers through the seed's faults,
//! recovery included, each asking again under the same key when an answer is lost, and an idle ticket unloads while
//! its timer waits. Every kind of fault a run takes stays on, at its usual weight: only more of the work comes
//! between two of them. Some tickets are doomed, so every delivery of their timer fails until the host gives up. And
//! between the rounds a host delivers timers of the scenario's choosing, as it may: one not due, one since spent or
//! replaced.
//!
//! On every transition, inside each node, every commit a caller was told of is still where it was told, no arming in
//! any log has fired twice or before it was due, and each commit names its actor's next due time. When the faults end
//! and time has passed with nothing asking, each ticket is asked for its real log. A view can't say this, since it can
//! hold a tail lost with its node. None holds an arming still live, each having fired or been given up on, and nothing
//! in any of them is newer than the asking: a ticket that sleeps wakes when asked, and fires what is still due, which
//! would read as a fire that came with nothing asking.
//!
//! The floor is at the bottom. A run that answers too few, crashes too few nodes in recovery, or fires or gives up on
//! too few timers, in those logs and with nothing asking, tested less than this says, and so fails.
use super::tickets::{Tickets, live_armings, move_of};
use crate::Ending;
use crate::heavy::{BUCKET_CEILING, Besides, Promises, RunShape, Shown, View, ViewRule, floor, look_besides, stopped};
use temper_ir::limits::WAKE_SCAN_EVERY;
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_sim::clients::{Asks, Clients, Shape};
use temper_sim::{Failure, Options, Request, Schedule, Sim, Step};

const SLOTS: usize = 8;
const CLIENTS: usize = 16;
const STEPS: usize = 24_000;
/// How many ordinary moves come between two draws for a fault, as in the orders' heavy scenario.
const WORK_BETWEEN_FAULTS: usize = 7;
/// How many asks are made once more when the faults have ended.
const ASKS_AGAIN: usize = 64;
/// How long a ticket stays loaded with nothing to do: past the gaps between asks of it, and well short of its timers.
const IDLE_MS: u64 = 8_000;
/// Long past any due time here, and past a host's retries of a doomed ticket, through its scans, with nothing asking.
const WATCHED_MS: u64 = 20 * WAKE_SCAN_EVERY.value().0;
/// One ticket of a slot's in this many is doomed.
const DOOMED_EVERY: u64 = 4;
/// How many notes a doomed ticket takes before its slot leaves it to its host.
const DOOMED_NOTES: u64 = 3;
/// A host chooses what it delivers this many times between two rounds, in this many rounds.
const ROUNDS: usize = 48;
const CHOSEN_A_ROUND: usize = 4;

/// A look runs at most this many seeds. Sesh's ruling on finding 43: with these floors as they stand, a look of 3 fails
/// on a run of low seeds by chance, and replayed over 1,000 seeds a look of 5 meets none.
const MOST_SEEDS: u64 = 5;

/// What a look must reach per run. A seed below one takes another seed, and a real fall fails. These don't move to fit a
/// seed: when a look falls short, the workload does more, or something is wrong.
const ANSWERED: u64 = 320;
const RECEIPTS: u64 = 160;
const KILLED_IN_RECOVERY: u64 = 11;
const FIRES: u64 = 47;
const GIVE_UPS: u64 = 1;
const ENDED_WITH_NOTHING_ASKING: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Absent,
    Held,
    Released,
    Doomed,
}

/// One ticket after another in each slot: once a ticket has expired or been left to its host, its slot takes up a new
/// one.
#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u64,
    status: Status,
    /// The last answer said it was not in the status this client thought.
    in_doubt: bool,
    notes: u64,
}

impl Slot {
    const fn next_ticket(&mut self) {
        self.generation += 1;
        self.status = Status::Absent;
        self.in_doubt = false;
        self.notes = 0;
    }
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
        let slot = self.slots[at];
        let some: &[&str] = match slot.status {
            Status::Absent if slot.generation % DOOMED_EVERY == 1 => &["Doom"],
            Status::Absent => &["Hold"],
            Status::Held => &["Note", "Remind", "Remind", "Quiet", "Release"],
            Status::Released => &["Note", "Rehold", "Rehold"],
            Status::Doomed => &["Note", "Note", "Note", "Mend"],
        };
        let ticket = ticket(at, slot.generation);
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
            (MoveReply::Applied { .. } | MoveReply::Replayed { .. }, "Doom") => slot.status = Status::Doomed,
            (MoveReply::Applied { .. } | MoveReply::Replayed { .. }, "Mend") => slot.next_ticket(),
            (MoveReply::Applied { .. } | MoveReply::Replayed { .. }, "Note") if slot.status == Status::Doomed => {
                slot.notes += 1;
                if slot.notes >= DOOMED_NOTES {
                    slot.next_ticket();
                }
            }
            (
                MoveReply::Refused {
                    reason: RefusedFor::RecordExists,
                },
                "Doom",
            ) => slot.status = Status::Doomed,
            (
                MoveReply::Refused {
                    reason: RefusedFor::RecordExists,
                },
                _,
            ) => slot.status = Status::Held,
            // Only an expired ticket is in neither status it might be thought to be in, so a second wrong guess ends it.
            (
                MoveReply::Refused {
                    reason: RefusedFor::WrongStatus,
                },
                _,
            ) if slot.in_doubt => slot.next_ticket(),
            (
                MoveReply::Refused {
                    reason: RefusedFor::WrongStatus,
                },
                _,
            ) => {
                slot.in_doubt = true;
                slot.status = match slot.status {
                    Status::Held => Status::Released,
                    Status::Released | Status::Absent | Status::Doomed => Status::Held,
                };
            }
            (MoveReply::Applied { .. } | MoveReply::Replayed { .. }, action) => {
                slot.in_doubt = false;
                match action {
                    "Hold" | "Rehold" => slot.status = Status::Held,
                    "Release" => slot.status = Status::Released,
                    _ => {}
                }
            }
            // A move that stopped before its key was looked up settled nothing.
            (MoveReply::Refused { .. } | MoveReply::BeforeItsKey { .. }, _) => {}
        }
    }
}

/// Each commit names its actor's next due time, a fire's and a give-up's included, as what its log leaves live says: an
/// unloaded holder reads nothing else to know when to wake.
#[derive(Debug, Default)]
struct NamesItsNextDue;
impl ViewRule for NamesItsNextDue {
    fn view(&mut self, view: &View<'_>) -> Result<(), String> {
        for at in 0..view.commits.len() {
            let live = live_armings(&view.commits[..=at]);
            let soonest = live.values().map(|one| &one.due).min();
            let commit = &view.commits[at];
            if commit.next_due.as_ref() != soonest {
                return Err(format!(
                    "{} at epoch {}, {} at position {}: its commit says it is next due at {:?}, and what its log leaves live says {soonest:?}",
                    view.actor,
                    view.epoch,
                    commit.action.as_str(),
                    commit.position,
                    commit.next_due
                ));
            }
        }
        Ok(())
    }
}

type Checks = Clients<TicketMoves, Promises<NamesItsNextDue>>;

/// A host may deliver what it likes, and may deliver it again. The next run of a timer of these tickets finds this in
/// its place: a held ticket's expiry, which its reminder comes due before; a row its timer last ran with, which is spent
/// or replaced by now, or which a cancel left behind.
fn a_host_chooses(rng: &mut Schedule, sim: &mut Sim<Tickets>, clients: &mut Checks) -> Result<(), Failure> {
    for _ in 0..CHOSEN_A_ROUND {
        let at = rng.choose(SLOTS);
        let slot = clients.asks().slots[at];
        let (timer, again) = match (slot.status, rng.choose(4)) {
            (Status::Doomed, kind) => ("doom", kind == 0),
            (Status::Released, _) => ("expiry", true),
            (_, 0) => ("reminder", true),
            (_, 1) => ("expiry", true),
            _ => ("expiry", false),
        };
        let step = Step::DeliverTimer {
            actor: ticket(at, slot.generation),
            timer: timer.to_owned(),
            again,
        };
        sim.apply(step, clients)?;
    }
    Ok(())
}

fn load() -> (RunShape, TicketMoves) {
    let run = RunShape {
        options: Options {
            steps: STEPS,
            work_between_faults: WORK_BETWEEN_FAULTS,
            bucket_ceiling: BUCKET_CEILING,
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
            notes: 0,
        }; SLOTS],
    };
    (run, moves)
}

/// Every arming in every real log has ended, and with nothing asking: no commit in any of them follows the looks.
fn every_arming_ended(seed: u64, sim: &mut Sim<Tickets>, clients: &mut Checks) -> Result<(), Failure> {
    let could_follow = clients.checks.could_follow_the_looks();
    for (ticket, log) in clients.checks.real_logs() {
        if let Some(commit) = log.commits.iter().find(|commit| commit.commit_time >= could_follow) {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket}'s {} at position {}, committed at {:?}, came only once a look asked at {could_follow:?}: with nothing asking it had not happened",
                    commit.action.as_str(),
                    commit.position,
                    commit.commit_time
                ),
            ));
        }
        let live = live_armings(&log.commits);
        if !live.is_empty() {
            return Err(stopped(
                sim,
                seed,
                format!(
                    "{ticket}'s real log leaves {live:?} live {} ms in, {WATCHED_MS} ms after the clients stopped asking",
                    sim.world().elapsed_ms()
                ),
            ));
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
    floor("a real log held a fire", shown.fires, shown.runs, FIRES)?;
    floor("a real log held a give-up", shown.give_ups, shown.runs, GIVE_UPS)?;
    floor(
        "a real log held an arming ended with nothing asking",
        shown.ended_with_nothing_asking,
        shown.runs,
        ENDED_WITH_NOTHING_ASKING,
    )?;
    floor(
        "a host delivered a timer of this scenario's choosing",
        shown.chosen_deliveries,
        shown.runs,
        1,
    )
}

pub fn run(seed: u64) -> Ending {
    let besides = Besides {
        rounds: ROUNDS,
        between_rounds: a_host_chooses,
        watch_ms: WATCHED_MS,
        most_seeds: MOST_SEEDS,
    };
    look_besides::<Tickets, _, NamesItsNextDue>(seed, load, &besides, every_arming_ended, enough)
}
