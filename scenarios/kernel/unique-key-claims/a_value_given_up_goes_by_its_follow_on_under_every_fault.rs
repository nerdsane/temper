//! Known failing, so it declares no covers line: DST-FINDINGS 165.
//! fact = "a value given up goes by the kernel's own follow-on under every default fault, a full disk among them"
//!
//! What `a_value_given_up_goes_by_the_kernels_own_follow_on` holds, with the full disk 1508b7800 took out of its
//! faults put back (history row 83), as decision 104 ordered ("taking the `DiskFull` filter off"). On seed 8 the
//! last create, of the value given up, ends with its task unable to tell how its move ended, every node up and no
//! fault drawn (DST-FINDINGS 165).
//!
//! A value a move gives up goes to its holder actor as the kernel's own typed follow-on, in the commit that gives it
//! up, so no name the kernel makes stands for it and no app's could (C-05). That commit holds it whole, and it reads
//! back from the row. Under the seed's faults, the holder's log frees that one slot, for the actor that gave it up,
//! under the key that commit stored for it, however many copies reach it. The sender's log journals how it ended, once,
//! and another record may then take the value.
use super::accounts::{Accounts, Checks, PAST_ANY_LEASE_MS, Run, ended, name, person, register, rename, the_registry};
use crate::Ending;
use temper_ir::values::{OpaqueId, Value};
use temper_kernel::claims::{ClaimFact, claims_in};
use temper_kernel::commit::{CommitRecord, MessageEnded};
use temper_kernel::outcome::ReadRequest;
use temper_sim::{Failure, Options, Sim};
use temper_step::Planned;

const RENAMED: &str = "renamed";
const TAKER: &str = "taker";
const GIVEN_UP: &str = "given-up@a";
const NEW: &str = "new@a";
const STEPS: usize = 3_000;
/// How many times a read of the two logs tries for an answer from both at once.
const READ_ROUNDS: usize = 8;

pub fn run(seed: u64) -> Ending {
    let options = Options {
        steps: STEPS,
        idle_ms: 400 * PAST_ANY_LEASE_MS,
        ..Options::default()
    };
    let mut checks = Checks::default();
    let sim = match Sim::<Accounts>::start(seed, options, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let mut run = Run::over(sim, checks, seed);
    let went = script(&mut run);
    ended(&run.sim, went.err())
}

/// The one give-up this commit holds, by its place among the follow-ons.
fn the_give_up(commit: &CommitRecord) -> Result<(usize, &Value, &[u8]), String> {
    let mut given_up = commit
        .follow_ons
        .iter()
        .enumerate()
        .filter_map(|(step, one)| match one {
            Planned::GiveUp { to, slot } => Some((step, to, slot)),
            _ => None,
        });
    match (given_up.next(), given_up.next()) {
        (Some((step, to, slot)), None) => Ok((step, to, slot.as_slice())),
        _ => Err(format!(
            "the commit at {} gave up one value and holds {:?}",
            commit.position, commit.follow_ons
        )),
    }
}

/// How many commits of this log say how the follow-on at this place ended, and whether all say it was applied.
fn endings(log: &[CommitRecord], sent_at: u64, step: u64) -> (usize, bool) {
    let of_it = log.iter().filter_map(|commit| commit.message_outcome.as_ref());
    let of_it: Vec<_> = of_it
        .filter(|outcome| outcome.sent_at == sent_at && outcome.step == step)
        .collect();
    (
        of_it.len(),
        of_it.iter().all(|outcome| outcome.ended == MessageEnded::Applied),
    )
}

/// A read brings an actor back to its holder, so its log reads as the real one, and an actor no node has loaded has no
/// log to read. A node may stop, and stays stopped through a mere passing of time, so each round asks from one node and
/// the next from another, with what stopped replaced between them.
fn both_read(run: &mut Run, holder: &str) -> Result<(), Failure> {
    let read = |id: &str| ReadRequest {
        record: name("Account"),
        id: OpaqueId::new(id.to_owned()),
        principal: person("a-person"),
    };
    let asks = [(holder, read("nobody")), (RENAMED, read(RENAMED))];
    for round in 0..READ_ROUNDS {
        let up = run.up();
        let mut answered = true;
        for (actor, asked) in &asks {
            let body = asked
                .to_bytes()
                .or_else(|why| run.stop(format!("a read's form: {why:?}")))?;
            answered &= run.call(up[round % up.len()], actor, &body)?.is_some();
        }
        if answered {
            return Ok(());
        }
        run.sim.quiet(&mut run.checks)?;
    }
    run.stop(format!(
        "{holder} and {RENAMED} did not both answer a read in {READ_ROUNDS} rounds"
    ))
}

fn script(run: &mut Run) -> Result<(), Failure> {
    run.committed("a create", RENAMED, register(RENAMED, "renamed-key", GIVEN_UP))?;
    let at = run.committed("a rename", RENAMED, rename(RENAMED, "onto-free", NEW))?;

    let log = run.log(RENAMED)?;
    let Some(commit) = log.iter().find(|commit| commit.position == at) else {
        return run.stop(format!("no commit at {at} in a log of {log:?}"));
    };
    let (step, to, slot) = match the_give_up(commit) {
        Ok(found) => found,
        Err(why) => return run.stop(why),
    };
    let holder = the_registry();
    if !matches!(to, Value::Id { record, id } if *record == name("Account") && id.as_str() == holder) {
        return run.stop(format!("a value of {holder} was given up to {to:?}"));
    }
    if slot.is_empty() {
        return run.stop("a value was given up with no slot");
    }
    let (slot, key) = (slot.to_vec(), commit.follow_on_keys.get(step).cloned());
    let step = u64::try_from(step).unwrap_or(u64::MAX);

    run.sim.run(&mut run.checks)?;
    run.sim.quiet(&mut run.checks)?;
    both_read(run, &holder)?;

    let frees_it = |commit: &CommitRecord| {
        let frees = |fact: &ClaimFact| matches!(fact, ClaimFact::GivenUp { slot: freed, by } if freed.0 == slot && by == RENAMED);
        claims_in(commit).iter().any(frees)
    };
    run.until("the holder's log freeing the slot given up", |run| {
        Ok(run.log(&holder)?.iter().any(frees_it))
    })?;
    let holder_log = run.log(&holder)?;
    let freed: Vec<_> = holder_log.iter().filter(|commit| frees_it(commit)).collect();
    if freed.len() != 1 || Some(&freed[0].key) != key.as_ref() {
        return run.stop(format!(
            "the slot given up under {key:?} was freed by the commits {freed:?} of {holder}'s log"
        ));
    }

    run.until("the sender's log saying how the give-up ended", |run| {
        Ok(endings(&run.log(RENAMED)?, at, step).0 > 0)
    })?;
    let (ended, applied) = endings(&run.log(RENAMED)?, at, step);
    if ended != 1 || !applied {
        return run.stop(format!(
            "the give-up at {at} ended {ended} times, each applied: {applied}"
        ));
    }

    run.committed(
        "a create of the value given up",
        TAKER,
        register(TAKER, "taker-key", GIVEN_UP),
    )?;
    run.logs_hold(&[RENAMED.to_owned(), TAKER.to_owned()])
}
