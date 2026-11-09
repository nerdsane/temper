//! covers = ["S-AUTH-01"]
//! route = "dst"
//!
//! Two people and an agent act on the same notes, and every request also says it is someone else: a header
//! naming the other person, an input and a record field named `acting_for` holding the other's id. A commit
//! holds who the credential said, whatever the rest of the request says (L2-117, upstream lead 10), under every
//! fault the seed draws. No raw credential or subject is in any row, or in what the door hands the actor, so
//! no module can ever be given one (ARN-499).
use super::world::{
    Claims, Issuer, Marks, Notes, Stop, Tenant, World, acts_in_tenant, asked_move, door_of, ended, in_a_world, input,
    presenting, text, with_faults, with_header,
};
use crate::Ending;
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_kernel::caller::{Arrival, CallerDoor, VerifiedCaller};
use temper_kernel::commit::{CommitCause, CommitKey};
use temper_kernel::platform::PlatformMachine;
use temper_sim::Schedule;

const ANN: &str = "subject-ann-7f3a";
const BOB: &str = "subject-bob-92c1";
const NOTES: [&str; 2] = ["note-0", "note-1"];
const MOVES: u64 = 6;

/// A request that says, in every way a request can, that it acts for someone else.
fn forging(credential: &str, other: &VerifiedCaller) -> Arrival {
    let other_id = other.principal.id().as_str();
    let forged = with_header(presenting(credential), "X-Acting-For", other_id);
    let forged = with_header(forged, "X-Principal", other_id);
    with_header(forged, "x-acting-for", other_id)
}

struct Verified {
    ann: VerifiedCaller,
    bob: VerifiedCaller,
    agent: VerifiedCaller,
    tenant: Tenant,
    credentials: [String; 3],
}

fn verify(world: &mut World<PlatformMachine>, door: &CallerDoor, seed: u64) -> Result<Verified, Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://acme.example/site", 1);
    world.bind(&tenant, &site, "records", Marks::PEOPLE)?;
    let now = world.now_ms();
    let credentials = [
        site.signed(&Claims::of("records", ANN, now)),
        site.signed(&Claims::of("records", BOB, now)),
        site.signed(&Claims::of("records", ANN, now).by_program("uploader")),
    ];
    world.checks.secrets.extend(credentials.iter().cloned());
    world.checks.secrets.extend([ANN.to_owned(), BOB.to_owned()]);
    let ann = world.verified(door, &presenting(&credentials[0]), "ann")?;
    let bob = world.verified(door, &presenting(&credentials[1]), "bob")?;
    let agent = world.verified(door, &presenting(&credentials[2]), "ann's agent")?;
    for caller in [&ann, &bob, &agent] {
        acts_in_tenant(caller, &tenant)?;
    }
    if ann.principal.kind() != CallerKind::Person || bob.principal.kind() != CallerKind::Person {
        return Err(format!("two people verified as {ann:?} and {bob:?}").into());
    }
    if agent.principal.kind() != CallerKind::AgentForPerson || agent.principal.acting_for() != Some(ann.principal.id())
    {
        return Err(format!("ann's agent verified as {agent:?}").into());
    }
    Ok(Verified {
        ann,
        bob,
        agent,
        tenant,
        credentials,
    })
}

fn act(world: &mut World<Notes>, door: &CallerDoor, verified: &Verified, seed: u64) -> Result<(), Stop> {
    let [ann, bob, agent] = [&verified.ann, &verified.bob, &verified.agent];
    world.checks.secrets.extend(verified.credentials.iter().cloned());
    world.checks.secrets.extend([ANN.to_owned(), BOB.to_owned()]);
    let forged = [
        (ann, forging(&verified.credentials[0], bob), bob),
        (bob, forging(&verified.credentials[1], ann), ann),
        (agent, forging(&verified.credentials[2], bob), bob),
    ];
    for note in NOTES {
        let (caller, arrival, other) = &forged[0];
        let asked = asked_move(
            "Write",
            note,
            &format!("first-{note}"),
            input([
                ("acting_for", text(other.principal.id().as_str())),
                ("note", text("made")),
            ]),
        );
        world.committed(door, caller, arrival, asked)?;
    }
    let mut turns = Schedule::stream(seed, "forgers");
    for at in 0..MOVES {
        let (caller, arrival, other) = &forged[turns.choose(forged.len())];
        let note = NOTES[turns.choose(NOTES.len())];
        let key = format!("edit-{at}");
        let forged_input = input([
            ("acting_for", text(other.principal.id().as_str())),
            ("note", text("edited")),
        ]);
        let position = world.committed(door, caller, arrival, asked_move("Edit", note, &key, forged_input))?;
        let commits = world.note_log(note)?;
        let Some(commit) = commits.iter().find(|commit| commit.position == position) else {
            return Err(format!("{note} holds nothing at {position}, where a move's answer says it is").into());
        };
        if commit.principal != caller.principal {
            return Err(format!(
                "{key} was verified as {:?}, and said it acted for {:?}, and its commit holds {:?}",
                caller.principal,
                other.principal.id(),
                commit.principal
            )
            .into());
        }
        if commit.cause != CommitCause::Move(Cause::Request) || commit.key != CommitKey::Caller(key.clone()) {
            return Err(format!("{key} committed as {:?} under {:?}", commit.cause, commit.key).into());
        }
        if !commit
            .platform_positions
            .iter()
            .any(|read| read.log == verified.tenant.log)
        {
            return Err(format!(
                "{key}'s commit names no position of {}, whose binding let it in: {:?}",
                verified.tenant.log, commit.platform_positions
            )
            .into());
        }
    }
    let callers: Vec<(VerifiedCaller, Arrival)> = forged
        .iter()
        .map(|(caller, arrival, _)| ((*caller).clone(), arrival.clone()))
        .collect();
    world.queue_work(door, &callers, &NOTES)?;
    world.under_faults()?;
    if world.checks.commits_read == 0 {
        return Err("no commit was ever held to who the door verified".into());
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    let door = door_of(seed);
    let mut traces = vec![];
    let went = in_a_world::<PlatformMachine, _>(seed, with_faults(), &mut traces, |world| verify(world, &door, seed))
        .and_then(|verified| {
            in_a_world::<Notes, _>(seed, with_faults(), &mut traces, |world| {
                act(world, &door, &verified, seed)
            })
        });
    ended(&traces, went)
}
