//! covers = ["S-VERIFY-06"]
//! route = "dst"
//!
//! A rule inside one actor that its search stopped short of and no proof shows reads as runtime-enforced, and that is
//! only safe if nothing can get past the check it generates. So the app here has two rules that are false, past where a
//! search's budget lets it go, and the machine is what stands in the way. Taken to the edge by moves one at a time, a
//! request, a follow-on the kernel delivers, a timer's fire and another actor's message are each refused naming the
//! rule, on the real machine, and that message's sender hears why. The seed's workload then runs under its faults over
//! that same record, every node dies and comes back, and the same moves are refused again. On every log of every node,
//! read here from the fields a commit wrote and with no generated check, no commit ever leaves a count at the edge or
//! a count that fell. The script asks the tally and the feeder as a node's door asks them, by type and id, and reads each
//! log under the name the door gives its actor.
use super::running::{COMMITS_IN_A_RUN, PAST_ANY_LEASE_MS, Run, STEPS, committed_at_least, ended, started, stopped};
use super::table_workload::scripted_on;
use super::texts::TALLIES;
use crate::Ending;
use std::collections::BTreeMap;
use temper_check::checker::verdict::{Assumes, Exploration, Facts, ProofOutcome, Reach, RuleKind, Verdict, verdict_of};
use temper_ir::kinds::principal::Cause;
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitCause, CommitRecord, MessageEnded, MoveReply, RefusedFor};
use temper_kernel::log::LOG_PREFIX;
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, NodeView, Request, Sim, Step};

const TALLY: &str = "edge-tally";
const FEEDER: &str = "edge-feeder";
const STAYS_LOW: &str = "count_stays_low";
const NEVER_FALLS: &str = "count_never_falls";
/// Its first rule's edge. No search inside a rule's budget comes near it.
const EDGE: i128 = 64;
/// Past the bell's wait, which is 40 seconds.
const PAST_THE_BELL_MS: u64 = 45_000;
/// How many times a script asks under one key before it says a node never answered.
const TRIES: usize = 8;
/// How many moves at the edge go out under faults, one for each client of a run.
const CLIENTS_AT_THE_EDGE: usize = 16;
/// Past a follow-on's delivery.
const PAST_A_DELIVERY_MS: u64 = 5_000;

/// The actor a node's door names for the record of this type and id, `<Set>-<id>`: the one it asks, and the one every
/// message to that record reaches.
fn at_the_door(record: &str, id: &str) -> String {
    let record = Name::parse(record).expect("a record type here is a name");
    name_at_the_door(&record, id)
}

/// The tally's actor, as the door names it.
fn tally() -> String {
    at_the_door("Tally", TALLY)
}

/// The feeder's actor, as the door names it.
fn feeder() -> String {
    at_the_door("Feeder", FEEDER)
}

/// Each script's key is its own.
#[derive(Default)]
struct Keys(u64);

impl Keys {
    fn next(&mut self) -> String {
        self.0 += 1;
        format!("script-{}", self.0)
    }
}

/// What its verdict is: its search stopped on a budget with no run, and the solver found only a model of its question.
fn verdict_of_a_stopped_rule() -> Result<(), String> {
    let verdict = verdict_of(&Facts {
        kind: RuleKind::Safety,
        reach: Reach::OneActor,
        exploration: Exploration::StoppedOnABudget,
        proof: ProofOutcome::SolverFoundAModel,
        assumes: Assumes::OnlyWhatTheKernelDoes,
    });
    if verdict == Verdict::RuntimeEnforced {
        Ok(())
    } else {
        Err(format!(
            "a one-actor rule its search stopped short of, with no proof, should be runtime-enforced, and it is {verdict:?}"
        ))
    }
}

fn up_nodes(sim: &Sim<ServedMachine>) -> Vec<u64> {
    sim.world().nodes().iter().map(NodeView::id).collect()
}

/// What a caller does: it asks again under its one key, until a holder answers. A node that lost the actor while it
/// was asked says nothing of the move, and the rule is what this looks at.
fn ask_until_answered(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    request: &Request,
) -> Result<MoveReply, Failure> {
    for _ in 0..TRIES {
        run.checks.reply = None;
        run.checks.not_answered = None;
        sim.send(1, &request.actor, &request.body, run)?;
        sim.drive(run, |_| true, |_| false)?;
        if run.checks.reply.is_none() {
            let up = up_nodes(sim);
            sim.pass(PAST_ANY_LEASE_MS, &up, run)?;
        }
        if let Some(reply) = run.checks.reply.take() {
            return MoveReply::from_bytes(&reply)
                .map_err(|why| stopped(sim, seed, format!("a reply does not read: {why:?}")));
        }
    }
    let said = run.checks.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
    Err(stopped(
        sim,
        seed,
        format!("{} was asked {TRIES} times and said {said}", request.actor),
    ))
}

/// It committed, on this asking or an earlier one under its key.
fn moved(sim: &Sim<ServedMachine>, seed: u64, what: &str, reply: &MoveReply) -> Result<u64, Failure> {
    match reply {
        MoveReply::Applied { position } | MoveReply::Replayed { position } => Ok(*position),
        other => Err(stopped(
            sim,
            seed,
            format!("{what} did not commit: it answered {other:?}"),
        )),
    }
}

fn must_commit(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    keys: &mut Keys,
    action: &str,
) -> Result<u64, Failure> {
    let request = scripted_on(&tally(), TALLY, "Tally", action, vec![], &keys.next());
    let reply = ask_until_answered(sim, run, seed, &request)?;
    moved(sim, seed, action, &reply)
}

fn must_be_broken(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    keys: &mut Keys,
    action: &str,
    rule: &str,
) -> Result<(), Failure> {
    let request = scripted_on(&tally(), TALLY, "Tally", action, vec![], &keys.next());
    match ask_until_answered(sim, run, seed, &request)? {
        MoveReply::Refused {
            reason: RefusedFor::RuleBroken { rule: broke, .. },
        } if broke.as_str() == rule => Ok(()),
        other => Err(stopped(
            sim,
            seed,
            format!("{action} would break {rule}, and it answered {other:?}"),
        )),
    }
}

/// The commits of this log, as the first node that can read it has them.
fn log_of(sim: &Sim<ServedMachine>, actor: &str) -> Result<Vec<CommitRecord>, String> {
    let world = sim.world();
    let nodes = world.nodes();
    for node in &nodes {
        if let Some(rows) = node.rows(actor, LOG_PREFIX)? {
            return rows
                .iter()
                .map(|(_, row)| {
                    CommitRecord::from_row(row).map_err(|why| format!("{actor}: a row does not read: {why:?}"))
                })
                .collect();
        }
    }
    Ok(Vec::new())
}

/// How many commits of this action this log holds that its rule refused, naming the rule, with nothing written, each
/// of a move with this cause.
fn refused_commits(
    sim: &Sim<ServedMachine>,
    seed: u64,
    action: &str,
    cause: Cause,
    rule: &str,
) -> Result<usize, Failure> {
    let log = log_of(sim, &tally()).map_err(|why| stopped(sim, seed, why))?;
    let refused = log.iter().filter(|commit| {
        commit.action.as_str() == action
            && commit.cause == CommitCause::Move(cause)
            && matches!(&commit.refused, Some(RefusedFor::RuleBroken { rule: broke, .. }) if broke.as_str() == rule)
    });
    let refused: Vec<&CommitRecord> = refused.collect();
    if refused.iter().any(|commit| !commit.written.is_empty()) {
        return Err(stopped(
            sim,
            seed,
            format!("a commit of {action} the rule refused wrote a record"),
        ));
    }
    Ok(refused.len())
}

/// How many messages this sender's log says the rule refused, each by its typed outcome.
fn senders_heard_the_rule(sim: &Sim<ServedMachine>, seed: u64) -> Result<usize, Failure> {
    let log = log_of(sim, &feeder()).map_err(|why| stopped(sim, seed, why))?;
    let heard = log.iter().filter(|commit| {
        commit.message_outcome.as_ref().is_some_and(|outcome| {
            matches!(
                &outcome.ended,
                MessageEnded::Refused { reason: RefusedFor::RuleBroken { rule, .. } } if rule.as_str() == STAYS_LOW
            )
        })
    });
    Ok(heard.count())
}

fn count_of(fields: &BTreeMap<Name, Value>) -> Option<i128> {
    let Some(Value::Int(count)) = fields.get(&Name::parse("count").ok()?) else {
        return None;
    };
    let total = count
        .magnitude()
        .iter()
        .fold(0_i128, |total, byte| total * 256 + i128::from(*byte));
    Some(if count.is_negative() { -total } else { total })
}

/// On every log of every node that can read one, what each commit wrote, with no generated check: nothing at the edge,
/// and nothing lower than its record held.
fn no_commit_broke_a_rule(sim: &Sim<ServedMachine>, seed: u64) -> Result<u64, Failure> {
    let mut read = 0;
    for node in sim.world().nodes() {
        for actor in node.actors() {
            let Some(rows) = node.rows(&actor, LOG_PREFIX).map_err(|why| stopped(sim, seed, why))? else {
                continue;
            };
            let mut held: Option<i128> = None;
            for (_, row) in &rows {
                let commit = CommitRecord::from_row(row)
                    .map_err(|why| stopped(sim, seed, format!("{actor}: a row does not read: {why:?}")))?;
                for written in &commit.written {
                    let Some(count) = count_of(&written.fields) else {
                        continue;
                    };
                    read += 1;
                    if count >= EDGE {
                        return Err(stopped(
                            sim,
                            seed,
                            format!("{actor}: {} left a count of {count}", commit.action.as_str()),
                        ));
                    }
                    if held.is_some_and(|was| count < was) {
                        return Err(stopped(
                            sim,
                            seed,
                            format!(
                                "{actor}: {} took a count from {held:?} to {count}",
                                commit.action.as_str()
                            ),
                        ));
                    }
                    held = Some(count);
                }
            }
        }
    }
    Ok(read)
}

/// Each way a move comes, refused at the edge. A request hears why. What the kernel moves leaves a commit that says.
fn every_way_is_refused(
    sim: &mut Sim<ServedMachine>,
    run: &mut Run,
    seed: u64,
    keys: &mut Keys,
) -> Result<(), Failure> {
    must_be_broken(sim, run, seed, keys, "add", STAYS_LOW)?;
    must_be_broken(sim, run, seed, keys, "take_back", NEVER_FALLS)?;

    let delivered_before = refused_commits(sim, seed, "add", Cause::IntentDelivery, STAYS_LOW)?;
    must_commit(sim, run, seed, keys, "add_later")?;
    let up = up_nodes(sim);
    sim.pass(PAST_A_DELIVERY_MS, &up, run)?;
    if refused_commits(sim, seed, "add", Cause::IntentDelivery, STAYS_LOW)? <= delivered_before {
        return Err(stopped(
            sim,
            seed,
            "a follow-on that would break the rule was delivered, and no commit of it says the rule refused it"
                .to_owned(),
        ));
    }

    let rung_before = refused_commits(sim, seed, "ring", Cause::TimerFire, STAYS_LOW)?;
    must_commit(sim, run, seed, keys, "arm")?;
    let up = up_nodes(sim);
    sim.pass(PAST_THE_BELL_MS, &up, run)?;
    if refused_commits(sim, seed, "ring", Cause::TimerFire, STAYS_LOW)? <= rung_before {
        return Err(stopped(
            sim,
            seed,
            "a fire that would break the rule came due, and no commit of it says the rule refused it".to_owned(),
        ));
    }

    let sent_before = refused_commits(sim, seed, "add", Cause::Message, STAYS_LOW)?;
    let heard_before = senders_heard_the_rule(sim, seed)?;
    let request = scripted_on(&feeder(), FEEDER, "Feeder", "feed", vec![], &keys.next());
    let reply = ask_until_answered(sim, run, seed, &request)?;
    moved(sim, seed, "feed", &reply)?;
    let up = up_nodes(sim);
    sim.pass(PAST_A_DELIVERY_MS, &up, run)?;
    if refused_commits(sim, seed, "add", Cause::Message, STAYS_LOW)? <= sent_before {
        return Err(stopped(
            sim,
            seed,
            "a message that would break the rule came, and no commit of it says the rule refused it".to_owned(),
        ));
    }
    if senders_heard_the_rule(sim, seed)? <= heard_before {
        return Err(stopped(
            sim,
            seed,
            "the rule refused a message, and its sender's log doesn't say so".to_owned(),
        ));
    }
    Ok(())
}

fn every_node_dies_and_comes_back(sim: &mut Sim<ServedMachine>, run: &mut Run) -> Result<(), Failure> {
    run.finish();
    sim.run(run)?;
    for node in up_nodes(sim) {
        sim.apply(Step::Crash(node), run)?;
    }
    sim.quiet(run)
}

fn script(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64) -> Result<(), Failure> {
    let mut keys = Keys::default();
    must_commit(sim, run, seed, &mut keys, "open")?;
    for _ in 1..EDGE {
        must_commit(sim, run, seed, &mut keys, "add")?;
    }
    let its_tally = Value::Id {
        record: Name::parse("Tally").map_err(|why| stopped(sim, seed, format!("{why:?}")))?,
        id: OpaqueId::new(TALLY.to_owned()),
    };
    let start = scripted_on(
        &feeder(),
        FEEDER,
        "Feeder",
        "start",
        vec![("tally".to_owned(), its_tally)],
        &keys.next(),
    );
    let reply = ask_until_answered(sim, run, seed, &start)?;
    moved(sim, seed, "start", &reply)?;
    every_way_is_refused(sim, run, seed, &mut keys)?;
    no_commit_broke_a_rule(sim, seed)?;

    // Half way through the faults, as many clients as there are carry a move at the edge, each through whatever the seed
    // does to it, so that what stops one is the rule under those faults and not a seed's luck in picking this record.
    let by_script = run.checks.seen.refusals_by_rules;
    sim.run_for(STEPS / 2, run)?;
    let at_the_edge: Vec<_> = (0..CLIENTS_AT_THE_EDGE)
        .map(|at| {
            let action = if at % 2 == 0 { "add" } else { "take_back" };
            scripted_on(&tally(), TALLY, "Tally", action, vec![], &keys.next())
        })
        .collect();
    run.ask_again(at_the_edge);
    sim.run_for(STEPS / 2, run)?;
    no_commit_broke_a_rule(sim, seed)?;
    if run.checks.seen.refusals_by_rules <= by_script {
        return Err(stopped(
            sim,
            seed,
            format!(
                "under faults no client's move was refused by a rule: {} answered as applied, {} refused, {} not answered",
                run.checks.seen.answered_applied, run.checks.seen.answered_refused, run.checks.seen.not_answered
            ),
        ));
    }

    every_node_dies_and_comes_back(sim, run)?;
    every_way_is_refused(sim, run, seed, &mut keys)?;
    let read = no_commit_broke_a_rule(sim, seed)?;
    if read == 0 {
        return Err(stopped(sim, seed, "no node's log held a count".to_owned()));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    if let Err(why) = verdict_of_a_stopped_rule() {
        return Ending::failed(String::new(), why);
    }
    let (mut sim, mut run) = match started(seed, TALLIES, STEPS) {
        Ok(started) => started,
        Err(ending) => return ending,
    };
    let went = script(&mut sim, &mut run, seed);
    ended(&sim, went.err(), committed_at_least(&run.checks, COMMITS_IN_A_RUN))
}
