//! covers = ["S-AUTH-01"]
//! route = "dst"
//!
//! A timer's fire is built from the commit that armed it: a new cause that says it is a fire and names that
//! commit, and the identities that commit stored, whoever has moved the record since and whichever node holds
//! it when it comes due (L2-045). A kernel commit acts as the platform, for no person. A later move changes
//! nothing already stored, so a replay reads each as it was. All of that holds under the seed's faults too, where
//! the workload arms the timer as well: every fire in the log runs as what armed it, and once the faults are over
//! the last arming has fired, naming it.
use super::world::{
    Claims, Issuer, LEASE_PASSED_MS, Marks, NUDGE_MS, Notes, Stop, World, asked_move, door_of, ended, in_a_world,
    input, presenting, text, with_faults,
};
use crate::Ending;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_kernel::caller::{CallerDoor, VerifiedCaller};
use temper_kernel::commit::{CommitCause, CommitRecord, KernelCause, KernelMove};
use temper_kernel::platform::PlatformMachine;
use temper_sim::Schedule;

const NOTE: &str = "nudged-note";
const ANN: &str = "subject-ann-51de";
const BOB: &str = "subject-bob-0e77";

/// A verified caller and what it presented.
type Presented = (VerifiedCaller, String);

fn verify(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<(Presented, Presented), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let ann = site.signed(&Claims::of("records", ANN, now));
    let bob = site.signed(&Claims::of("records", BOB, now));
    Ok((
        (world.verified(door, &presenting(&ann), "ann")?, ann),
        (world.verified(door, &presenting(&bob), "bob")?, bob),
    ))
}

fn a_fire_in(commits: &[CommitRecord]) -> Option<&CommitRecord> {
    commits
        .iter()
        .find(|commit| commit.cause == CommitCause::Move(Cause::TimerFire))
}

fn act(
    world: &mut World<Notes>,
    door: &CallerDoor,
    ((ann, ann_credential), (bob, bob_credential)): &(Presented, Presented),
    seed: u64,
) -> Result<(), Stop> {
    let some = || input([("acting_for", text("no one")), ("note", text("n"))]);
    let as_ann = presenting(ann_credential);
    let as_bob = presenting(bob_credential);
    world.committed(door, ann, &as_ann, asked_move("Write", NOTE, "made", some()))?;
    let armed_at = world.committed(door, ann, &as_ann, asked_move("Remind", NOTE, "armed", vec![]))?;
    // Bob moves the note after Ann armed its timer, so the fire must not read the last mover.
    let moved_at = world.committed(door, bob, &as_bob, asked_move("Edit", NOTE, "later", some()))?;
    if Schedule::stream(seed, "who-holds-the-fire").choose(2) == 0 {
        world.holder_dies(NOTE)?;
    }
    let due = u64::try_from(NUDGE_MS).unwrap_or(0) + LEASE_PASSED_MS;
    let up: Vec<u64> = world.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    world.sim.pass(due, &up, &mut world.checks)?;
    let commits = world.note_log(NOTE)?;
    let Some(fire) = a_fire_in(&commits) else {
        return Err(format!("{NOTE} was armed at {armed_at} and has no fire").into());
    };
    if fire.principal != ann.principal {
        return Err(format!(
            "the fire of a timer {:?} armed runs as {:?}, after {:?} moved at {moved_at}",
            ann.principal, fire.principal, bob.principal
        )
        .into());
    }
    if fire.caused_by() != Some(armed_at) {
        return Err(format!(
            "the fire names {:?} as its cause, and {armed_at} armed it",
            fire.caused_by()
        )
        .into());
    }

    // A kernel commit runs as the platform, for no person.
    let period = KernelMove {
        cause: KernelCause::Period { period: 1 },
    };
    if world.ask_now(NOTE, &period.to_bytes())?.is_none() {
        return Err("a kernel move was never answered".into());
    }
    let commits = world.note_log(NOTE)?;
    let Some(kernel) = commits
        .iter()
        .find(|commit| matches!(commit.cause, CommitCause::Kernel(_)))
    else {
        return Err("a kernel move answered and its log holds no such commit".into());
    };
    if kernel.principal.kind() != CallerKind::Platform || kernel.principal.acting_for().is_some() {
        return Err(format!("a kernel commit runs as {:?}", kernel.principal).into());
    }

    let callers = [(ann.clone(), as_ann), (bob.clone(), as_bob)];
    world.queue_work(door, &callers, &[NOTE])?;
    world.under_faults()?;

    // With the faults over and the last arming's time passed, it has fired, as whoever armed it.
    world.faults_over()?;
    let last_due = u64::try_from(NUDGE_MS).unwrap_or(0) + LEASE_PASSED_MS;
    let up: Vec<u64> = world.sim.world().nodes().iter().map(temper_sim::NodeView::id).collect();
    world.sim.pass(last_due, &up, &mut world.checks)?;
    let commits = world.note_log(NOTE)?;
    let reminds = commits.iter().filter(|commit| commit.action.as_str() == "Remind");
    if let Some(armed) = reminds.last() {
        let fired = commits.iter().find(|commit| {
            commit.cause == CommitCause::Move(Cause::TimerFire) && commit.caused_by() == Some(armed.position)
        });
        match fired {
            Some(fire) if fire.principal == armed.principal => {}
            other => {
                return Err(format!(
                    "the last arming, at {} by {:?}, came to this fire after the faults: {other:?}",
                    armed.position, armed.principal
                )
                .into());
            }
        }
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| verify(world, &door, seed))
        .and_then(|callers| {
            in_a_world::<Notes, _>(seed, with_faults(), &mut traces, |world| {
                act(world, &door, &callers, seed)
            })
        });
    ended(&traces, went)
}
